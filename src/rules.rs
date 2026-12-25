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
    #[serde(default)]
    pub docker: Docker,
    #[serde(flatten)]
    unknown: Unknown,
}

/// Keys that mean nothing: misspelled, or known only to a newer version of the app.
type Unknown = std::collections::BTreeMap<String, toml::Value>;

/// What to offer from Docker. On by default, also for rules files made before this section existed.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Docker {
    pub unused_images: bool,
    pub build_cache: bool,
    pub unused_volumes: bool,
}

impl Default for Docker {
    fn default() -> Self {
        Self { unused_images: true, build_cache: true, unused_volumes: true }
    }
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
    /// A link to the version in use: only the versions older than that one are offered.
    #[serde(default)]
    pub current: Option<String>,
    #[serde(flatten)]
    unknown: Unknown,
}

impl Location {
    /// A rule with an unknown key is not used: the key could have limited what it offers.
    pub fn is_understood(&self) -> bool {
        self.unknown.is_empty()
    }

    /// Is it the version in use, or a newer one (maybe being installed right now)?
    /// If that can't be told, everything counts as used.
    pub fn in_use(&self, path: &Path) -> bool {
        let Some(link) = &self.current else { return false };
        let older = || {
            let target = std::fs::canonicalize(expand(link)).ok()?;
            let dir = std::fs::canonicalize(path.parent()?).ok()?;
            let current = dir.join(target.strip_prefix(&dir).ok()?.components().next()?);
            let modified = |p: &Path| std::fs::symlink_metadata(p).ok()?.modified().ok();
            Some(dir.join(path.file_name()?) != current && modified(path)? < modified(&current)?)
        };
        !older().unwrap_or(false)
    }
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
    #[serde(flatten)]
    unknown: Unknown,
}

impl Default for ProjectScan {
    fn default() -> Self {
        Self { roots: vec!["~".into()], max_depth: default_depth(), skip: vec![], unknown: Unknown::new() }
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
    /// Offer only these folders inside `dir`, each on its own.
    #[serde(default)]
    pub only: Vec<String>,
    #[serde(flatten)]
    unknown: Unknown,
}

impl Artifact {
    /// See [`Location::is_understood`].
    pub fn is_understood(&self) -> bool {
        self.unknown.is_empty()
    }

    /// What to offer once `dir` is found.
    pub fn offered(&self, dir: &Path) -> Vec<PathBuf> {
        if self.only.is_empty() { vec![dir.to_path_buf()] } else { self.only.iter().map(|o| dir.join(o)).collect() }
    }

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
/// Returns the rules and an optional warning to show in the UI. What is wrong with a rule is only told:
/// the scan itself never offers anything protected, and skips rules it doesn't understand.
pub fn load() -> (Rules, Option<String>) {
    let path = user_rules_path();
    if !path.exists() {
        return (builtin(), None);
    }
    let outdated = refresh_user_rules();
    match load_file(&path) {
        Ok(r) => {
            let errors: Vec<String> = validate(&r).into_iter().filter(|i| i.error).map(|i| i.text).collect();
            let warning = if let Some(first) = errors.first() {
                Some(i18n::tf("rules_invalid", &[("n", &errors.len().to_string()), ("err", first)]))
            } else {
                outdated.then(|| i18n::t("rules_outdated").to_string())
            };
            (r, warning)
        }
        Err(err) => {
            let path = path.display().to_string();
            (builtin(), Some(i18n::tf("rules_error", &[("path", &path), ("err", &err)])))
        }
    }
}

// ── Protection ─────────────────────────────────────────────────────────────

/// Folders (relative to home) whose own data or settings are inside. No rule can ever offer one of these, a
/// folder that contains one, or anything directly in one, whatever the rules file says. Deeper folders can be
/// offered: ~/Library/Application Support/Slack/Cache. "" is the home folder itself.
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
    "Library/Containers",
    "Library/Group Containers",
    ".config",
    ".local/share",
    ".rustup",
    ".claude",
    ".orbstack",
    ".secrets",
];

/// Folders nothing at all can be offered from.
pub const SEALED: &[&str] = &[
    "Library/Application Support/MobileSync",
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
    ".android/avd",
    ".cargo/bin",
    ".Trash",
];

/// Kept among the caches, but not caches: files not uploaded yet, local databases, environments.
/// A folder with one of them inside is left out of the results, which is no mistake of the rule.
const KEPT: &[&str] = &[
    "Library/Caches/rclone/vfs",
    "Library/Caches/rclone/vfsMeta",
    "Library/Caches/deno/location_data",
    "Library/Caches/pypoetry/virtualenvs",
];

/// The same for things that can be anywhere: the edit history of JetBrains IDEs and Android Studio,
/// and the mark of a Maven artifact that was built here and may exist nowhere else.
const KEPT_NAMES: &[&str] = &["LocalHistory", "maven-metadata-local.xml"];

/// Is `path`, or anything in it by its place, one of [`KEPT`]? What is deeper is checked by name.
pub fn is_kept(path: &Path) -> bool {
    in_home(path).is_none_or(|rel| listed(KEPT, |p| p.starts_with(&rel) || rel.starts_with(p)))
}

pub fn is_kept_name(name: &std::ffi::OsStr) -> bool {
    KEPT_NAMES.iter().any(|k| name == *k)
}

/// `path` relative to home, as it is on the disk: links on the way to it are followed (not `path` itself), and
/// the case of letters doesn't matter, as it doesn't for macOS. `None` if it is not in the home folder.
fn in_home(path: &Path) -> Option<PathBuf> {
    if path.components().any(|c| c == std::path::Component::ParentDir) {
        return None;
    }
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let home = home();
    let home = std::fs::canonicalize(&home).unwrap_or(home);
    // Rules are also checked for folders that this Mac doesn't have.
    let real = path.ancestors().skip(1).find_map(|a| Some(std::fs::canonicalize(a).ok()?.join(path.strip_prefix(a).ok()?)))?;
    lower(&real).strip_prefix(lower(&home)).ok().map(Path::to_path_buf)
}

fn listed(list: &[&str], test: impl Fn(&Path) -> bool) -> bool {
    list.iter().any(|p| test(Path::new(&p.to_lowercase())))
}

/// Must `path` never be offered or deleted?
pub fn is_protected(path: &Path) -> bool {
    let Some(rel) = in_home(path) else { return true };
    // A folder right in the home folder is never offered as a whole.
    rel.components().count() < 2
        || listed(PROTECTED, |p| p.starts_with(&rel) || rel.parent() == Some(p))
        || listed(SEALED, |p| p.starts_with(&rel) || rel.starts_with(p))
}

/// The same for a file found by its extension: it may be right in a folder like Downloads.
pub fn is_protected_file(path: &Path) -> bool {
    !std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) || holds_no_files_to_offer(path)
}

fn holds_no_files_to_offer(file: &Path) -> bool {
    in_home(file).is_none_or(|rel| rel.components().count() < 2 || listed(SEALED, |p| rel.starts_with(p)))
}

/// Can't the entries of this folder be offered one by one?
pub fn is_protected_list(folder: &Path) -> bool {
    in_home(folder).is_none_or(|rel| {
        // Right in the home folder only the folders of tools, like ~/.pnpm-store.
        (rel.components().count() < 2 && !rel.to_string_lossy().starts_with('.')) || listed(PROTECTED, |p| p == rel) || listed(SEALED, |p| rel.starts_with(p))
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
    let mut unknown = |who: &str, keys: &Unknown| {
        for key in keys.keys() {
            err(format!("{who}: unknown key `{key}`"));
        }
    };
    unknown("rules", &rules.unknown);
    unknown("project_scan", &rules.project_scan.unknown);
    rules.location.iter().for_each(|l| unknown(&format!("location \"{}\"", l.name), &l.unknown));
    rules.artifact.iter().for_each(|a| unknown(&format!("artifact \"{}\"", a.name), &a.unknown));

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
            if expanded.components().any(|c| c == std::path::Component::ParentDir) {
                err(format!("{who}: \"{pattern}\" must not contain `..`"));
                continue;
            }
            // The pattern itself is checked too: what it could match may not exist on this Mac.
            let mut candidates = vec![expanded.clone()];
            match glob::glob(&expanded.to_string_lossy()) {
                Ok(matches) => candidates.extend(matches.flatten().filter(|m| *m != expanded)),
                Err(e) => {
                    err(format!("{who}: \"{pattern}\" is not a valid pattern: {e}"));
                    continue;
                }
            }
            for m in candidates {
                let shown = format!("~/{}", m.strip_prefix(&home).unwrap_or(&m).display());
                let bad = match loc.mode {
                    // The matched folder itself would be deleted.
                    Mode::Itself => is_protected(&m),
                    // Each entry inside it would be offered: the folder must not hold user data.
                    Mode::Children => is_protected_list(&m),
                    // Only files with listed extensions, directly inside.
                    Mode::Files => holds_no_files_to_offer(&m.join("file")),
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
        if a.only.iter().any(|o| o.is_empty() || o.contains('/') || o == "." || o == "..") {
            err(format!("{who}: `only` must be a list of folder names"));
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

/// The built-in rules that the user's copy was made from, or was last compared with.
fn base_path() -> PathBuf {
    user_rules_path().with_file_name(".rules-builtin.toml")
}

/// The built-in rules of the versions that didn't write [`base_path`] yet (0.1.0 to 0.1.2), by [`fnv`].
const RELEASED: &[u64] = &[0x8480bc7ec9286173, 0x888bfba48eb6536f];

/// FNV-1a: the hashes of the standard library may change from version to version.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3))
}

/// A copy the user never changed gets the rules of this version. Returns whether a changed one
/// lacks them: fixes of the built-in rules don't reach it.
pub fn refresh_user_rules() -> bool {
    let read = |p: PathBuf| std::fs::read_to_string(p).ok();
    let (Some(user), base) = (read(user_rules_path()), read(base_path())) else { return false };
    if user == DEFAULT_RULES || base.as_deref() == Some(DEFAULT_RULES) {
        return false;
    }
    if base.as_ref() == Some(&user) || (base.is_none() && RELEASED.contains(&fnv(user.as_bytes()))) {
        return std::fs::write(user_rules_path(), DEFAULT_RULES).and_then(|()| mark_merged()).is_err();
    }
    true
}

/// Remembers that the user's rules have been compared with the built-in rules of this version.
pub fn mark_merged() -> std::io::Result<()> {
    std::fs::write(base_path(), DEFAULT_RULES)
}

/// Creates the user copy from the built-in rules if it doesn't exist yet.
pub fn ensure_user_rules() -> std::io::Result<PathBuf> {
    let path = user_rules_path();
    refresh_user_rules();
    if !path.exists() {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&path, DEFAULT_RULES)?;
        mark_merged()?;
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
    fn only_versions_older_than_the_current_are_offered() {
        let dir = std::env::temp_dir().join(format!("cleaner-versions-{}", std::process::id()));
        let versions = dir.join("versions");
        std::fs::create_dir_all(&versions).unwrap();
        for (n, name) in ["1", "2", "3"].iter().enumerate() {
            let file = std::fs::File::create(versions.join(name)).unwrap();
            file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1000 * n as u64)).unwrap();
        }
        let link = dir.join("tool");
        let mut location: super::Location = toml::from_str("name = \"x\"\npaths = []").unwrap();
        let offered = |l: &super::Location| ["1", "2", "3"].map(|v| !l.in_use(&versions.join(v)));
        assert_eq!(offered(&location), [true; 3]);
        location.current = Some(link.display().to_string());
        assert_eq!(offered(&location), [false; 3]); // no link
        std::os::unix::fs::symlink(versions.join("2"), &link).unwrap();
        assert_eq!(offered(&location), [true, false, false]);
        std::fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink("/usr/bin/true", &link).unwrap();
        assert_eq!(offered(&location), [false; 3]); // installed in another way
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn docker_is_on_unless_switched_off() {
        let docker = |text: &str| toml::from_str::<super::Rules>(text).map(|r| (r.docker.unused_images, r.docker.build_cache));
        assert_eq!(docker(""), Ok((true, true)));
        assert_eq!(docker("[docker]\nunused_images = false"), Ok((false, true)));
        assert!(docker("[docker]\ncontainers = true").is_err());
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
            "Library/Caches/Google/AndroidStudio2025.1/LocalHistory",
            ".cache/some-tool/token",
        ] {
            assert!(!offered(&h.join(p)), "{p} is offered");
        }
        // The caches around them still are.
        for p in ["Library/Caches/JetBrains/IdeaIC2025.2/index", "Library/Caches/com.example", "Library/Caches/JNA", "Library/Caches/Google/Chrome"] {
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
        for p in [
            "Library/Caches/../../Documents",
            "Library/Caches/../Keychains",
            "library/mail/V10",
            "DOCUMENTS",
            ".ssh/id_ed25519",
            ".SSH/keys/old",
            "Library/Keychains/login.keychain-db",
            "Documents/report",
            "Library/Application Support/Slack",
            ".pnpm-store",
        ] {
            assert!(super::is_protected(&h.join(p)), "{p}");
        }
        for p in ["Library/Application Support/Slack/Cache", ".local/share/pnpm/store", ".local/share/claude/versions/1"] {
            assert!(!super::is_protected(&h.join(p)), "{p}");
        }
        for (p, protected) in [("Projects", true), (".ssh", true), ("Downloads", true), (".pnpm-store", false), ("Library/Logs", false)] {
            assert_eq!(super::is_protected_list(&h.join(p)), protected, "{p}");
        }
        assert!(super::is_kept(&h.join("Library/Caches/rclone")) && super::is_kept(&h.join("Library/Caches/deno/location_data/x")));
        assert!(!super::is_kept(&h.join("Library/Caches/com.example")));
    }

    #[test]
    fn a_link_on_the_way_is_followed() {
        let base = super::home().join(format!("Library/Caches/cleaner-link-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        std::os::unix::fs::symlink(super::home().join("Documents"), base.join("link")).unwrap();
        let (inside, link) = (super::is_protected(&base.join("link/report")), super::is_protected(&base.join("link")));
        std::fs::remove_dir_all(&base).unwrap();
        assert!(inside);
        assert!(!link); // deleting the link itself leaves Documents alone
    }

    #[test]
    fn mistakes_in_rules_are_found() {
        let errors = |text: &str| {
            let rules = toml::from_str(text).unwrap();
            super::validate(&rules).into_iter().filter(|i| i.error).count()
        };
        let location = |rest: &str| format!("[[location]]\nname = \"x\"\ncategory = \"dev\"\n{rest}");
        assert_eq!(errors(&location("paths = [\"~/Library/Caches/x\"]")), 0);
        assert_eq!(errors(&location("paths = [\"~/Library/Caches/x\"]\ncurent = \"~/x\"")), 1);
        assert_eq!(errors(&location("paths = [\"~/Library/Caches/[x\"]")), 1);
        assert_eq!(errors(&location("paths = [\"~/Library/Caches/../../Documents\"]")), 1);
        assert_eq!(errors(&location("paths = [\"~/.ssh/*\"]")).min(1), 1);
        assert_eq!(errors(&location("paths = [\"~/.ssh\"]\nmode = \"files\"\nextensions = [\"pub\"]")), 1);
        assert_eq!(errors("min_size = 3"), 1);
        assert!(!toml::from_str::<super::Rules>(&location("paths = []\ncurent = \"x\"")).unwrap().location[0].is_understood());
    }

    #[test]
    fn released_rules_are_recognized() {
        assert_eq!(super::fnv(b""), 0xcbf29ce484222325);
        assert_eq!(super::fnv(b"a"), 0xaf63dc4c8601ec8c);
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
