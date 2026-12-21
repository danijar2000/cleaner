//! Rule database: known cache locations + heuristics for build artifacts.

use crate::i18n;
use serde::Deserialize;
use std::path::{Path, PathBuf};

pub const DEFAULT_RULES: &str = include_str!("../rules.toml");

#[derive(Debug, Clone, Deserialize)]
pub struct Rules {
    #[serde(default = "default_min_size")]
    pub min_size_mb: u64,
    #[serde(default)]
    pub location: Vec<Location>,
    #[serde(default)]
    pub project_scan: ProjectScan,
    #[serde(default)]
    pub artifact: Vec<Artifact>,
}

fn default_min_size() -> u64 {
    1
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[serde(rename = "self")]
    Itself,
    Children,
    Files,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Location {
    pub name: String,
    #[serde(default)]
    pub category: String,
    pub paths: Vec<String>,
    #[serde(default = "default_mode")]
    pub mode: Mode,
    #[serde(default)]
    pub extensions: Vec<String>,
    /// Delete permanently instead of moving to Trash (e.g. the Trash itself).
    #[serde(default)]
    pub permanent: bool,
}

fn default_mode() -> Mode {
    Mode::Itself
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProjectScan {
    #[serde(default)]
    pub roots: Vec<String>,
    #[serde(default = "default_depth")]
    pub max_depth: usize,
    #[serde(default)]
    pub skip: Vec<String>,
}

impl Default for ProjectScan {
    fn default() -> Self {
        Self { roots: vec!["~".into()], max_depth: default_depth(), skip: vec![] }
    }
}

fn default_depth() -> usize {
    10
}

#[derive(Debug, Clone, Deserialize)]
pub struct Artifact {
    pub dir: String,
    pub markers: Vec<String>,
    pub name: String,
}

impl Artifact {
    /// Does any of the sibling file names match one of the markers?
    pub fn matches(&self, siblings: &[String]) -> bool {
        self.markers.iter().any(|m| {
            if let Some(ext) = m.strip_prefix('*') {
                siblings.iter().any(|s| s.ends_with(ext))
            } else {
                siblings.iter().any(|s| s == m)
            }
        })
    }
}

pub fn home() -> PathBuf {
    dirs::home_dir().expect("no home directory")
}

pub fn expand(p: &str) -> String {
    if p == "~" {
        home().to_string_lossy().into_owned()
    } else if let Some(rest) = p.strip_prefix("~/") {
        home().join(rest).to_string_lossy().into_owned()
    } else {
        p.to_string()
    }
}

/// User-editable copy of the rules.
pub fn user_rules_path() -> PathBuf {
    home().join("Library/Application Support/Cleaner/rules.toml")
}

pub fn builtin() -> Rules {
    toml::from_str::<Rules>(DEFAULT_RULES).expect("built-in rules.toml is invalid")
}

/// Parses a rules file.
pub fn load_file(path: &Path) -> Result<Rules, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    toml::from_str::<Rules>(&text).map_err(|e| e.to_string())
}

/// Loads the user's rules if present, otherwise the built-in ones.
/// Returns the rules and an optional warning to show in the UI.
pub fn load() -> (Rules, Option<String>) {
    let path = user_rules_path();
    if !path.exists() {
        return (builtin(), None);
    }
    match load_file(&path) {
        Ok(r) => (r, None),
        Err(err) => {
            let path = path.display().to_string();
            (builtin(), Some(i18n::tf("rules_error", &[("path", &path), ("err", &err)])))
        }
    }
}

// ── Protection ─────────────────────────────────────────────────────────────

/// Folders (relative to home) that hold user data or settings. No rule can ever offer
/// one of these, or a folder that contains one of them, for deletion — whatever the
/// rules file says. "" is the home folder itself.
pub const PROTECTED: &[&str] = &[
    "",
    "Desktop",
    "Documents",
    "Downloads",
    "Pictures",
    "Movies",
    "Music",
    "Public",
    "Applications",
    "Library",
    "Library/Application Support",
    "Library/Application Support/MobileSync",
    "Library/Containers",
    "Library/Group Containers",
    "Library/Mobile Documents",
    "Library/CloudStorage",
    "Library/Keychains",
    "Library/Preferences",
    "Library/Mail",
    "Library/Messages",
    "Library/Calendars",
    "Library/Safari",
    "Library/Photos",
    "Library/Accounts",
    "Library/Cookies",
    "Library/Developer/CoreSimulator/Devices",
    "Library/Developer/Xcode/Archives",
    ".ssh",
    ".gnupg",
    ".aws",
    ".kube",
    ".docker",
    ".config",
    ".local/share",
    ".rustup",
    ".cargo/bin",
    ".Trash",
];

/// Is `path` a protected folder, or does it contain one?
pub fn is_protected(path: &Path) -> bool {
    let home = home();
    if !path.starts_with(&home) {
        return true;
    }
    PROTECTED.iter().any(|p| {
        let protected = if p.is_empty() { home.clone() } else { home.join(p) };
        protected.starts_with(path)
    })
}

// ── Validation ─────────────────────────────────────────────────────────────

pub const CATEGORIES: &[&str] = &["dev", "ide", "apps", "caches", "logs", "downloads", "projects"];

pub struct Issue {
    pub error: bool,
    pub text: String,
}

/// Checks rules for mistakes and dangerous entries. Glob patterns are expanded
/// against this Mac's disk, so the result reflects what would really be offered.
pub fn validate(rules: &Rules) -> Vec<Issue> {
    let mut out = Vec::new();
    let mut err = |text: String| out.push(Issue { error: true, text });
    let home = home();

    for loc in &rules.location {
        let who = format!("location \"{}\"", loc.name);
        if loc.paths.is_empty() {
            err(format!("{who}: `paths` is empty"));
        }
        if loc.mode == Mode::Files && loc.extensions.is_empty() {
            err(format!("{who}: mode \"files\" needs `extensions`"));
        }
        for pattern in &loc.paths {
            let expanded = PathBuf::from(expand(pattern));
            if !expanded.starts_with(&home) || expanded == home {
                err(format!("{who}: \"{pattern}\" must be inside the home folder (start with ~/)"));
                continue;
            }
            let matches: Vec<PathBuf> = glob::glob(&expanded.to_string_lossy())
                .map(|g| g.flatten().collect())
                .unwrap_or_default();
            // Without wildcards the path is checked even if it doesn't exist on this Mac.
            let candidates = if pattern.contains('*') { matches } else { vec![expanded] };
            for m in candidates {
                let shown = format!("~/{}", m.strip_prefix(&home).unwrap_or(&m).display());
                let bad = match loc.mode {
                    // The matched folder itself would be deleted.
                    Mode::Itself => is_protected(&m),
                    // Each entry inside it would be offered: the folder must not hold user data.
                    Mode::Children => PROTECTED.iter().any(|p| home.join(p) == m) || m == home,
                    // Only files with listed extensions, directly inside.
                    Mode::Files => false,
                };
                if bad {
                    err(format!("{who}: \"{shown}\" is protected user data and can't be offered in mode {:?}", loc.mode));
                }
            }
        }
    }
    for a in &rules.artifact {
        let who = format!("artifact \"{}\"", a.name);
        if a.dir.is_empty() || a.dir.contains('/') {
            err(format!("{who}: `dir` must be a single folder name"));
        }
        if a.markers.is_empty() {
            err(format!("{who}: `markers` is empty — any folder named \"{}\" would match", a.dir));
        }
    }
    for loc in &rules.location {
        if !CATEGORIES.contains(&loc.category.as_str()) {
            out.push(Issue {
                error: false,
                text: format!(
                    "location \"{}\": unknown category \"{}\" (use one of: {})",
                    loc.name,
                    loc.category,
                    CATEGORIES.join(", ")
                ),
            });
        }
    }
    out
}

/// Creates the user copy from the built-in rules if it doesn't exist yet.
pub fn ensure_user_rules() -> std::io::Result<PathBuf> {
    let path = user_rules_path();
    if !path.exists() {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&path, DEFAULT_RULES)?;
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    #[test]
    fn builtin_rules_parse() {
        let r: super::Rules = toml::from_str(super::DEFAULT_RULES).unwrap();
        assert!(!r.location.is_empty());
        assert!(!r.artifact.is_empty());
    }

    #[test]
    fn builtin_rules_have_no_errors() {
        let errors: Vec<String> =
            super::validate(&super::builtin()).into_iter().filter(|i| i.error).map(|i| i.text).collect();
        assert!(errors.is_empty(), "{errors:#?}");
    }

    /// Neither these paths nor any folder containing them may match a built-in location.
    #[test]
    fn builtin_rules_never_offer_user_data() {
        let opts = glob::MatchOptions { require_literal_separator: true, ..Default::default() };
        let offered = |path: &std::path::Path| {
            super::builtin().location.iter().filter(|l| l.mode != super::Mode::Files).any(|l| {
                l.paths.iter().any(|p| {
                    let mut pattern = super::expand(p);
                    if l.mode == super::Mode::Children {
                        pattern.push_str("/*");
                    }
                    let pattern = glob::Pattern::new(&pattern).unwrap();
                    path.ancestors().any(|a| pattern.matches_path_with(a, opts))
                })
            })
        };
        let h = super::home();
        for p in [
            "Library/Caches/JetBrains/IdeaIC2025.2/LocalHistory",
            "Library/Caches/JetBrains/IdeaIC2025.2/caches",
            "Library/Containers/com.apple.mail/Data/Library/Mail Downloads",
            ".cache/some-tool/token",
        ] {
            assert!(!offered(&h.join(p)), "{p} is offered");
        }
        // The caches around them still are.
        for p in ["Library/Caches/JetBrains/IdeaIC2025.2/index", "Library/Caches/com.example", "Library/Caches/JNA"] {
            assert!(offered(&h.join(p)), "{p} is not offered");
        }
    }

    #[test]
    fn protection() {
        let h = super::home();
        assert!(super::is_protected(&h));
        assert!(super::is_protected(&h.join("Documents")));
        assert!(super::is_protected(&h.join("Library/Developer/CoreSimulator"))); // contains Devices
        assert!(super::is_protected(std::path::Path::new("/tmp/x")));
        assert!(!super::is_protected(&h.join("Library/Caches/com.example")));
        assert!(!super::is_protected(&h.join("Documents/proj/node_modules")));
    }

    #[test]
    fn dangerous_rules_are_rejected() {
        let r: super::Rules = toml::from_str(
            r#"
            [[location]]
            name = "bad"
            category = "caches"
            paths = ["~/Documents", "/etc"]
            mode = "self"
            [[location]]
            name = "bad children"
            category = "caches"
            paths = ["~/Library/Application Support"]
            mode = "children"
            [[artifact]]
            dir = "build"
            markers = []
            name = "x"
            "#,
        )
        .unwrap();
        let errors = super::validate(&r).into_iter().filter(|i| i.error).count();
        assert_eq!(errors, 4);
    }
}
