//! Background scanning and deletion.

use crate::docker;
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
    /// Something inside Docker; `path` is then only its name.
    pub docker: Option<docker::Target>,
}

impl Item {
    /// Its deletion can lose data for good.
    pub fn may_hold_data(&self) -> bool {
        matches!(self.docker, Some(docker::Target::Volume(_)))
    }

    /// Only its owner knows whether it is needed: "select all" leaves it out. Besides volumes these are Docker
    /// images with a name (maybe built here) and disk images in Downloads (not all of them are installers).
    pub fn by_hand(&self) -> bool {
        self.may_hold_data()
            || self.category == "downloads"
            || matches!(&self.docker, Some(docker::Target::Image { names, .. }) if !names.is_empty())
    }
}

/// State shared between the worker thread and the UI.
#[derive(Default)]
pub struct Progress {
    pub current: Mutex<PathBuf>,
    pub done: AtomicUsize,
    pub total: AtomicUsize,
    /// Found by the scan, or freed by the deletion.
    pub found_bytes: AtomicU64,
    /// Moved to the Trash: still on the disk.
    pub trashed_bytes: AtomicU64,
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
    measure(path, progress, |_| false).unwrap_or(0)
}

/// The same, or `None` as soon as `stop` says so about the name of something inside.
fn measure(path: &Path, progress: &Progress, stop: impl Fn(&std::ffi::OsStr) -> bool) -> Option<u64> {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return Some(0) };
    if !meta.is_dir() {
        return Some(meta.blocks() * 512);
    }
    let dev = meta.dev();
    let mut total = meta.blocks() * 512;
    let mut stack = vec![path.to_path_buf()];
    let mut n = 0usize;
    while let Some(dir) = stack.pop() {
        if progress.cancelled() {
            return Some(total);
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let Ok(m) = entry.metadata() else { continue }; // DirEntry::metadata doesn't follow symlinks
            if m.dev() != dev {
                continue; // another filesystem mounted inside — not ours
            }
            if stop(&entry.file_name()) {
                return None;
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
    Some(total)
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
        if !self.progress.cancelled() && !rules::is_protected(&path) {
            self.add_checked(path, name, category, permanent);
        }
    }

    /// Adds what is known not to be protected.
    fn add_checked(&mut self, path: PathBuf, name: &str, category: &str, permanent: bool) {
        if self.progress.cancelled() || self.overlaps(&path) || rules::is_kept(&path) {
            return;
        }
        if let (Ok(a), Ok(b)) = (std::fs::symlink_metadata(&path), std::fs::metadata(rules::home())) {
            if a.dev() != b.dev() {
                return;
            }
        }
        self.progress.set_current(&path);
        let Some(size) = measure(&path, self.progress, rules::is_kept_name) else { return };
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
            docker: None,
        };
        self.found(item);
    }

    fn found(&mut self, item: Item) {
        self.progress.found_bytes.fetch_add(item.size, Ordering::Relaxed);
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

/// Disk images that are open now.
fn mounted_images() -> Vec<PathBuf> {
    let info = std::process::Command::new("/usr/bin/hdiutil").arg("info").output();
    let text = info.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let paths = text.lines().filter_map(|l| l.strip_prefix("image-path")?.trim_start().strip_prefix(": "));
    paths.map(PathBuf::from).collect()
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
    progress.total.store(rules.location.len() + project_steps.len() + 1, Ordering::Relaxed);

    let mut c = Collector { progress: &progress, items: vec![], min_size: rules.min_size_mb * 1024 * 1024 };

    // 1. Known locations.
    for loc in rules.location.iter().filter(|l| l.is_understood()) {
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
                        if std::fs::symlink_metadata(&path).is_ok() && !loc.in_use(&path) {
                            c.add(path, &loc.name, &loc.category, loc.permanent);
                        }
                    }
                    Mode::Children => {
                        if !is_real_dir(&path) || rules::is_protected_list(&path) {
                            continue;
                        }
                        let Ok(rd) = std::fs::read_dir(&path) else {
                            push_err(&progress, i18n::tf("no_access", &[("path", &path.display().to_string())]));
                            continue;
                        };
                        for e in rd.flatten() {
                            if e.file_name() == ".DS_Store" || loc.in_use(&e.path()) {
                                continue;
                            }
                            c.add(e.path(), &loc.name, &loc.category, loc.permanent);
                        }
                    }
                    Mode::Files => {
                        let Ok(rd) = std::fs::read_dir(&path) else { continue };
                        let mounted = mounted_images();
                        for e in rd.flatten() {
                            let p = e.path();
                            if rules::is_protected_file(&p) || mounted.contains(&p) {
                                continue;
                            }
                            let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase());
                            if ext.is_some_and(|x| loc.extensions.iter().any(|w| w.eq_ignore_ascii_case(&x))) && !loc.in_use(&p) {
                                c.add_checked(p, &loc.name, &loc.category, loc.permanent);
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

    // 3. Docker.
    if !progress.cancelled() {
        scan_docker(&rules.docker, &mut c);
    }
    progress.done.fetch_add(1, Ordering::Relaxed);

    progress.finished.store(true, Ordering::Relaxed);
}

fn scan_docker(rules: &rules::Docker, c: &mut Collector) {
    if !rules.unused_images && !rules.build_cache && !rules.unused_volumes {
        return;
    }
    c.progress.set_current(Path::new("Docker"));
    let Some(engine) = docker::Engine::local(&c.progress.cancel) else { return };
    match engine.find(rules, &c.progress.cancel) {
        Ok(found) => {
            // Small ones too: images often share their layers, and only removing all of them frees those.
            for f in found {
                let (name, category) = match f.target {
                    docker::Target::Image { .. } => ("Docker image", "dev"),
                    docker::Target::BuildCache => ("Docker build cache", "dev"),
                    docker::Target::Volume(_) if f.size < c.min_size => continue,
                    docker::Target::Volume(_) => ("Docker volume", "volumes"),
                };
                c.found(Item {
                    path: f.label().into(),
                    name: name.into(),
                    category: category.into(),
                    size: f.size,
                    permanent: true,
                    checked: false,
                    docker: Some(f.target),
                });
            }
        }
        Err(_) if c.progress.cancelled() => {}
        Err(e) => push_err(c.progress, format!("Docker: {e}")),
    }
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
        if let Some(a) = rules.artifact.iter().find(|a| &a.dir == name && a.is_understood() && a.matches(&names)) {
            found.extend(a.offered(&e.path()).into_iter().filter(|p| is_real_dir(p)).map(|p| (p, a.name.clone())));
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
    rel.components().count() >= 2 && path.is_absolute() && !(rules::is_protected(path) && rules::is_protected_file(path))
}

/// Is another disk mounted somewhere in this folder? Deleting would empty that one too.
fn has_other_disk(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return false };
    let mut stack = if meta.is_dir() { vec![path.to_path_buf()] } else { vec![] };
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            // Only folders can be mount points.
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            if entry.metadata().is_ok_and(|m| m.dev() != meta.dev()) {
                return true;
            }
            stack.push(entry.path());
        }
    }
    false
}

/// Deletes the given items. Items with `permanent` (or when `to_trash` is false)
/// are removed directly, others are moved to the Trash.
pub fn delete(items: Vec<Item>, to_trash: bool, progress: Arc<Progress>) {
    use trash::macos::{DeleteMethod, TrashContextExtMacos};
    let mut ctx = trash::TrashContext::default();
    ctx.set_delete_method(DeleteMethod::NsFileManager);

    let engine = items.iter().any(|i| i.docker.is_some()).then(|| docker::Engine::local(&progress.cancel)).flatten();
    progress.total.store(items.len(), Ordering::Relaxed);
    for mut item in items {
        if progress.cancelled() {
            break;
        }
        item.permanent |= !to_trash || item.docker.is_some();
        progress.set_current(&item.path);
        let path = &item.path;
        let res: Result<(), String> = if let Some(target) = &item.docker {
            match &engine {
                Some(engine) => engine.delete(target, &progress.cancel),
                None => Err(i18n::t("docker_not_running").to_string()),
            }
        } else if !is_safe_to_delete(path) {
            Err(i18n::t("unsafe_path").to_string())
        } else {
            match std::fs::symlink_metadata(path) {
                Err(_) => Ok(()), // already gone
                Ok(meta) => {
                    if has_other_disk(path) {
                        Err(i18n::t("other_disk").to_string())
                    } else if !item.permanent {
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
                let bytes = if item.permanent { &progress.found_bytes } else { &progress.trashed_bytes };
                bytes.fetch_add(item.size, Ordering::Relaxed);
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

/// Size for people, in decimal units like everywhere in macOS (1 GB = 1000 MB).
pub fn human(bytes: u64) -> String {
    let units = i18n::size_units();
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1000.0 && i < units.len() - 1 {
        v /= 1000.0;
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
