//! Background scanning and deletion.

use crate::i18n;
use crate::rules::{self, Mode, Rules};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
pub struct Item {
    pub path: PathBuf,
    pub name: String,
    pub category: String,
    pub size: u64,
    pub permanent: bool,
    pub checked: bool,
}

/// State shared between the worker thread and the UI.
#[derive(Default)]
pub struct Progress {
    pub current: Mutex<PathBuf>,
    pub done: AtomicUsize,
    pub total: AtomicUsize,
    pub found_bytes: AtomicU64,
    pub found_count: AtomicUsize,
    pub finished: AtomicBool,
    pub cancel: AtomicBool,
    pub results: Mutex<Vec<Item>>,
    pub errors: Mutex<Vec<String>>,
}

impl Progress {
    fn set_current(&self, p: &Path) {
        if let Ok(mut c) = self.current.lock() {
            c.clear();
            c.push(p);
        }
    }
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
    pub fn fraction(&self) -> f32 {
        let t = self.total.load(Ordering::Relaxed).max(1);
        self.done.load(Ordering::Relaxed) as f32 / t as f32
    }
}

/// Disk usage (allocated blocks) of a file or directory tree; never follows symlinks.
pub fn disk_usage(path: &Path, progress: &Progress) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return 0 };
    if !meta.is_dir() {
        return meta.blocks() * 512;
    }
    let dev = meta.dev();
    let mut total = meta.blocks() * 512;
    let mut stack = vec![path.to_path_buf()];
    let mut n = 0usize;
    while let Some(dir) = stack.pop() {
        if progress.cancelled() {
            return total;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let Ok(m) = entry.metadata() else { continue }; // DirEntry::metadata doesn't follow symlinks
            if m.dev() != dev {
                continue; // another filesystem mounted inside — not ours
            }
            total += m.blocks() * 512;
            if m.is_dir() {
                stack.push(entry.path());
            }
            n += 1;
            if n % 512 == 0 {
                progress.set_current(&entry.path());
            }
        }
    }
    total
}

struct Collector<'a> {
    progress: &'a Progress,
    items: Vec<Item>,
    min_size: u64,
}

impl Collector<'_> {
    /// Path already covered (equal / nested / parent) by an earlier, more specific item?
    fn overlaps(&self, p: &Path) -> bool {
        self.items.iter().any(|i| p.starts_with(&i.path) || i.path.starts_with(p))
    }

    fn add(&mut self, path: PathBuf, name: &str, category: &str, permanent: bool) {
        // Hard guard: protected folders are never offered, whatever the rules say.
        if self.progress.cancelled() || rules::is_protected(&path) || self.overlaps(&path) {
            return;
        }
        if let (Ok(a), Ok(b)) = (std::fs::symlink_metadata(&path), std::fs::metadata(rules::home())) {
            if a.dev() != b.dev() {
                return;
            }
        }
        self.progress.set_current(&path);
        let size = disk_usage(&path, self.progress);
        if size < self.min_size {
            return;
        }
        let item = Item {
            path,
            name: name.to_string(),
            category: category.to_string(),
            size,
            permanent,
            checked: false,
        };
        self.progress.found_bytes.fetch_add(size, Ordering::Relaxed);
        self.progress.found_count.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut r) = self.progress.results.lock() {
            r.push(item.clone());
        }
        self.items.push(item);
    }
}

fn glob_paths(pattern: &str) -> Vec<PathBuf> {
    let expanded = rules::expand(pattern);
    match glob::glob(&expanded) {
        Ok(paths) => paths.flatten().collect(),
        Err(_) => vec![],
    }
}

fn is_real_dir(p: &Path) -> bool {
    std::fs::symlink_metadata(p).map(|m| m.is_dir()).unwrap_or(false)
}

pub fn scan(rules: Rules, progress: Arc<Progress>) {
    let home = rules::home();
    let trash = home.join(".Trash");
    let home_dev = std::fs::metadata(&home).map(|m| m.dev()).unwrap_or(0);
    let skip: Vec<String> = rules.project_scan.skip.clone();

    // Top-level dirs of each project root become individual progress steps.
    let mut project_steps: Vec<PathBuf> = Vec::new();
    for root in &rules.project_scan.roots {
        let root = PathBuf::from(rules::expand(root));
        if let Ok(rd) = std::fs::read_dir(&root) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if e.file_type().map(|t| t.is_dir()).unwrap_or(false) && !should_skip(&name, &skip) {
                    project_steps.push(e.path());
                }
            }
        }
    }
    progress.total.store(rules.location.len() + project_steps.len(), Ordering::Relaxed);

    let mut c = Collector { progress: &progress, items: vec![], min_size: rules.min_size_mb * 1024 * 1024 };

    // 1. Known locations.
    for loc in &rules.location {
        if progress.cancelled() {
            break;
        }
        for pattern in &loc.paths {
            for path in glob_paths(pattern) {
                // Never touch anything outside the home folder or the home folder itself.
                // The Trash is never scanned: it has its own "Empty Trash" button.
                if !path.starts_with(&home) || path == home || path.starts_with(&trash) || trash.starts_with(&path) {
                    continue;
                }
                match loc.mode {
                    Mode::Itself => {
                        if std::fs::symlink_metadata(&path).is_ok() {
                            c.add(path, &loc.name, &loc.category, loc.permanent);
                        }
                    }
                    Mode::Children => {
                        if !is_real_dir(&path) {
                            continue;
                        }
                        let Ok(rd) = std::fs::read_dir(&path) else {
                            push_err(&progress, i18n::tf("no_access", &[("path", &path.display().to_string())]));
                            continue;
                        };
                        for e in rd.flatten() {
                            if e.file_name() == ".DS_Store" {
                                continue;
                            }
                            c.add(e.path(), &loc.name, &loc.category, loc.permanent);
                        }
                    }
                    Mode::Files => {
                        let Ok(rd) = std::fs::read_dir(&path) else { continue };
                        for e in rd.flatten() {
                            let p = e.path();
                            let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase());
                            if ext.is_some_and(|x| loc.extensions.iter().any(|w| w.eq_ignore_ascii_case(&x))) {
                                c.add(p, &loc.name, &loc.category, loc.permanent);
                            }
                        }
                    }
                }
            }
        }
        progress.done.fetch_add(1, Ordering::Relaxed);
    }

    // 2. Heuristic search for build artifacts in projects.
    for step in project_steps {
        if progress.cancelled() {
            break;
        }
        let mut found = Vec::new();
        walk_projects(&step, home_dev, 1, &rules, &skip, &progress, &mut found);
        for (path, name) in found {
            c.add(path, &name, "projects", false);
        }
        progress.done.fetch_add(1, Ordering::Relaxed);
    }

    progress.finished.store(true, Ordering::Relaxed);
}

fn should_skip(name: &str, skip: &[String]) -> bool {
    name.starts_with('.')
        || name.ends_with(".app")
        || name.ends_with(".photoslibrary")
        || name.ends_with(".bundle")
        || skip.iter().any(|s| s == name)
}

fn walk_projects(
    dir: &Path,
    dev: u64,
    depth: usize,
    rules: &Rules,
    skip: &[String],
    progress: &Progress,
    found: &mut Vec<(PathBuf, String)>,
) {
    if progress.cancelled() || depth > rules.project_scan.max_depth {
        return;
    }
    // Never cross into other filesystems (OrbStack/Docker mounts, network shares, disk images).
    if std::fs::symlink_metadata(dir).map(|m| m.dev() != dev).unwrap_or(true) {
        return;
    }
    progress.set_current(dir);
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let entries: Vec<_> = rd.flatten().collect();
    let names: Vec<String> = entries.iter().map(|e| e.file_name().to_string_lossy().into_owned()).collect();

    for (e, name) in entries.iter().zip(&names) {
        // file_type() does not follow symlinks.
        if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        if let Some(a) = rules.artifact.iter().find(|a| &a.dir == name && a.matches(&names)) {
            found.push((e.path(), a.name.clone()));
            continue;
        }
        if should_skip(name, skip) {
            continue;
        }
        walk_projects(&e.path(), dev, depth + 1, rules, skip, progress, found);
    }
}

fn push_err(progress: &Progress, msg: String) {
    if let Ok(mut e) = progress.errors.lock() {
        e.push(msg);
    }
}

/// Extra guard before deleting anything.
fn is_safe_to_delete(path: &Path) -> bool {
    let home = rules::home();
    let Ok(rel) = path.strip_prefix(&home) else { return false };
    // At least two levels below home (e.g. ~/.npm/_cacache, ~/Library/Caches/x).
    rel.components().count() >= 2 && path.is_absolute() && !rules::is_protected(path)
}

/// Deletes the given items. Items with `permanent` (or when `to_trash` is false)
/// are removed directly, others are moved to the Trash.
pub fn delete(items: Vec<Item>, to_trash: bool, progress: Arc<Progress>) {
    use trash::macos::{DeleteMethod, TrashContextExtMacos};
    let mut ctx = trash::TrashContext::default();
    ctx.set_delete_method(DeleteMethod::NsFileManager);

    progress.total.store(items.len(), Ordering::Relaxed);
    for item in items {
        if progress.cancelled() {
            break;
        }
        progress.set_current(&item.path);
        let path = &item.path;
        let res: Result<(), String> = if !is_safe_to_delete(path) {
            Err(i18n::t("unsafe_path").to_string())
        } else {
            match std::fs::symlink_metadata(path) {
                Err(_) => Ok(()), // already gone
                Ok(meta) => {
                    if to_trash && !item.permanent {
                        ctx.delete(path).map_err(|e| e.to_string())
                    } else if meta.is_dir() {
                        remove_dir_all_forced(path).map_err(|e| e.to_string())
                    } else {
                        std::fs::remove_file(path).map_err(|e| e.to_string())
                    }
                }
            }
        };
        match res {
            Ok(()) => {
                progress.found_bytes.fetch_add(item.size, Ordering::Relaxed);
                if let Ok(mut r) = progress.results.lock() {
                    r.push(item);
                }
            }
            Err(e) => push_err(&progress, format!("{}: {e}", path.display())),
        }
        progress.done.fetch_add(1, Ordering::Relaxed);
    }
    progress.finished.store(true, Ordering::Relaxed);
}

/// remove_dir_all that also handles read-only directories (e.g. Go module cache).
fn remove_dir_all_forced(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            make_writable(path);
            std::fs::remove_dir_all(path)
        }
        Err(e) => Err(e),
    }
}

fn make_writable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let mut stack = vec![path.to_path_buf()];
    while let Some(p) = stack.pop() {
        let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
        if m.is_dir() {
            let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(m.mode() | 0o700));
            if let Ok(rd) = std::fs::read_dir(&p) {
                stack.extend(rd.flatten().map(|e| e.path()));
            }
        }
    }
}

/// Full Disk Access check: these files are only readable with FDA.
pub fn has_full_disk_access() -> bool {
    let home = rules::home();
    let probes = [
        home.join("Library/Application Support/com.apple.TCC/TCC.db"),
        home.join("Library/Safari/Bookmarks.plist"),
        PathBuf::from("/Library/Application Support/com.apple.TCC/TCC.db"),
    ];
    for p in probes {
        match std::fs::File::open(&p) {
            Ok(_) => return true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return false,
        }
    }
    false
}

pub fn human(bytes: u64) -> String {
    let units = i18n::size_units();
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{bytes} {}", units[0]) } else { format!("{v:.1} {}", units[i]) }
}

pub fn display_path(p: &Path) -> String {
    let home = rules::home();
    match p.strip_prefix(&home) {
        Ok(rel) => format!("~/{}", rel.display()),
        Err(_) => p.display().to_string(),
    }
}

/// Size of the user's Trash (None if it can't be read, e.g. without Full Disk Access).
pub fn trash_size() -> Option<u64> {
    let trash = rules::home().join(".Trash");
    let rd = std::fs::read_dir(&trash).ok()?;
    let p = Progress::default();
    Some(rd.flatten().map(|e| disk_usage(&e.path(), &p)).sum())
}

/// Empties the Trash exactly like Finder's "Empty Trash" (all volumes).
pub fn empty_trash() -> Result<(), String> {
    let out = std::process::Command::new("osascript")
        .args(["-e", "tell application \"Finder\" to empty trash"])
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if err.contains("-1743") {
            Err(i18n::t("finder_denied").to_string())
        } else {
            Err(err)
        }
    }
}
