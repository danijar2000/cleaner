//! What takes up the startup disk, counted in the background: the numbers of
//! System Settings → General → Storage, as close as public interfaces allow.

use crate::rules;
use objc2_foundation::{
    NSNumber, NSString, NSURL, NSURLResourceKey, NSURLVolumeAvailableCapacityForImportantUsageKey,
    NSURLVolumeLocalizedNameKey, NSURLVolumeTotalCapacityKey,
};
use std::collections::HashSet;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Threads that read folders, for each group of folders.
const THREADS: usize = 4;
const DATA_VOLUME: &str = "/System/Volumes/Data";

/// Sizes in bytes; `None` while a size is not known yet or can't be read.
#[derive(Debug, Clone, Default)]
pub struct Storage {
    pub volume: String,
    pub total: u64,
    /// Like in System Settings, this includes what macOS frees by itself when space is needed.
    pub free: u64,
    pub applications: Option<u64>,
    pub developer: Option<u64>,
    pub documents: Option<u64>,
    pub icloud: Option<u64>,
    pub mail: Option<u64>,
    pub photos: Option<u64>,
    pub macos: Option<u64>,
    /// Everything was counted (false also after a stopped count).
    pub complete: bool,
}

impl Storage {
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.free)
    }

    /// Whatever belongs to nothing else; known only when everything else is.
    pub fn system_data(&self) -> Option<u64> {
        let rest = [self.applications, self.developer, self.documents, self.icloud, self.mail, self.photos, self.macos];
        self.complete.then(|| self.used().saturating_sub(rest.into_iter().flatten().sum()))
    }
}

/// A count running in the background.
#[derive(Default)]
pub struct Job {
    pub data: Mutex<Storage>,
    pub finished: AtomicBool,
    pub cancel: AtomicBool,
}

impl Job {
    pub fn is_finished(&self) -> bool {
        self.finished.load(Ordering::Acquire)
    }
}

/// Starts counting. Without Full Disk Access (`fda`) the folders macOS guards are left alone,
/// so that it doesn't ask about each of them.
pub fn start(fda: bool) -> Arc<Job> {
    let job = Arc::new(Job::default());
    let j = job.clone();
    std::thread::spawn(move || {
        count(&j, fda);
        j.finished.store(true, Ordering::Release);
    });
    job
}

fn count(job: &Job, fda: bool) {
    let home = rules::home();
    let library = home.join("Library");
    {
        let mut s = job.data.lock().unwrap();
        s.volume = volume_name().unwrap_or_else(|| "Macintosh HD".into());
        s.total = volume_number(unsafe { NSURLVolumeTotalCapacityKey }).unwrap_or(0);
        s.free = volume_number(unsafe { NSURLVolumeAvailableCapacityForImportantUsageKey }).unwrap_or(0);
        s.macos = system_volumes();
    }

    // The programs with their data and caches.
    let mut applications = vec![PathBuf::from("/Applications"), home.join("Applications")];
    applications.extend(["Application Support", "Caches"].map(|d| library.join(d)));
    // The home folder without what is counted elsewhere.
    let mut not_documents = vec![library.clone(), home.join("Applications"), home.join(".Trash")];
    let photos = photo_libraries(&home.join("Pictures"));
    not_documents.extend(photos.iter().cloned());
    if fda {
        applications.extend(["Containers", "Group Containers"].map(|d| library.join(d)));
    } else {
        not_documents.extend(["Pictures", "Music", "Movies"].map(|d| home.join(d)));
    }
    let developer = [library.join("Developer"), PathBuf::from("/Library/Developer")];
    let guarded = |paths: Vec<PathBuf>| if fda { paths } else { vec![] };
    let icloud = guarded(vec![library.join("Mobile Documents")]);
    let mail = guarded(vec![library.join("Mail")]);
    let photos = guarded(photos);

    let size = |roots: &[PathBuf], skip: &[PathBuf]| usage(roots, skip, &job.cancel);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let n = size(&applications, &[]);
            job.data.lock().unwrap().applications = n;
        });
        scope.spawn(|| {
            let n = size(&[home.clone()], &not_documents);
            job.data.lock().unwrap().documents = n;
        });
        scope.spawn(|| {
            let n = size(&developer, &[]);
            job.data.lock().unwrap().developer = n;
            if fda {
                let (icloud, mail, photos) = (size(&icloud, &[]), size(&mail, &[]), size(&photos, &[]));
                let mut s = job.data.lock().unwrap();
                (s.icloud, s.mail, s.photos) = (icloud, mail, photos);
            }
        });
    });
    let complete = !job.cancel.load(Ordering::Relaxed);
    let mut s = job.data.lock().unwrap();
    s.complete = complete && s.total > 0;
}

/// Disk space taken by the folders without the `skip` ones; `None` when cancelled. Symlinks and other
/// disks (OrbStack mounts, disk images) are not followed, files with several names are counted once.
fn usage(roots: &[PathBuf], skip: &[PathBuf], cancel: &AtomicBool) -> Option<u64> {
    let disk = std::fs::metadata(rules::home()).ok()?.dev();
    let total = AtomicU64::new(0);
    let linked = Mutex::new(HashSet::new());
    let queue = Mutex::new(roots.to_vec());
    // Folders in the queue or being read; the work is over when there are none.
    let pending = AtomicUsize::new(roots.len());

    let read = |dir: &Path| {
        // Checked for the roots too: /Applications could be a link to another disk.
        let mut size = match std::fs::symlink_metadata(dir) {
            Ok(m) if m.is_dir() && m.dev() == disk => m.blocks() * 512,
            _ => return,
        };
        let mut folders = Vec::new();
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                let path = entry.path();
                if !skip.contains(&path) {
                    folders.push(path);
                }
            } else if let Ok(m) = entry.metadata()
                && m.dev() == disk
                && (m.nlink() == 1 || linked.lock().unwrap().insert(m.ino()))
            {
                size += m.blocks() * 512;
            }
        }
        total.fetch_add(size, Ordering::Relaxed);
        pending.fetch_add(folders.len(), Ordering::SeqCst);
        queue.lock().unwrap().append(&mut folders);
    };
    std::thread::scope(|scope| {
        for _ in 0..THREADS {
            scope.spawn(|| {
                while pending.load(Ordering::SeqCst) > 0 && !cancel.load(Ordering::Relaxed) {
                    let next = queue.lock().unwrap().pop();
                    match next {
                        Some(dir) => {
                            read(&dir);
                            pending.fetch_sub(1, Ordering::SeqCst);
                        }
                        None => std::thread::sleep(Duration::from_millis(1)),
                    }
                }
            });
        }
    });
    (!cancel.load(Ordering::Relaxed)).then(|| total.into_inner())
}

fn photo_libraries(pictures: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(pictures) else { return vec![] };
    entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "photoslibrary")).collect()
}

/// What the volumes of macOS itself take: everything used on the disk except the Data volume.
fn system_volumes() -> Option<u64> {
    let out = std::process::Command::new("/bin/df").args(["-k", DATA_VOLUME]).output().ok()?;
    parse_df(&String::from_utf8_lossy(&out.stdout))
}

/// All volumes share the space of the disk: total − available − used by this volume = used by the others.
fn parse_df(out: &str) -> Option<u64> {
    let mut columns = out.lines().nth(1)?.split_whitespace().skip(1).map(|c| c.parse::<u64>().ok());
    let (total, used, available) = (columns.next()??, columns.next()??, columns.next()??);
    Some(total.saturating_sub(used + available) * 1024)
}

fn volume_number(key: &NSURLResourceKey) -> Option<u64> {
    let value = volume_value(key)?.downcast::<NSNumber>().ok()?;
    Some(value.as_u64())
}

fn volume_name() -> Option<String> {
    let value = volume_value(unsafe { NSURLVolumeLocalizedNameKey })?.downcast::<NSString>().ok()?;
    Some(value.to_string())
}

fn volume_value(key: &NSURLResourceKey) -> Option<objc2::rc::Retained<objc2::runtime::AnyObject>> {
    let url = NSURL::fileURLWithPath(&NSString::from_str("/"));
    let mut value = None;
    // SAFETY: the out-pointer accepts any object; callers check its class.
    unsafe { url.getResourceValue_forKey_error(&mut value, key) }.ok()?;
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn df_gives_the_size_of_the_other_volumes() {
        let out = "Filesystem 1024-blocks Used Available Capacity iused ifree %iused Mounted on\n\
                   /dev/disk3s1 1000 600 300 67% 1 2 0% /System/Volumes/Data\n";
        assert_eq!(parse_df(out), Some(100 * 1024));
        assert_eq!(parse_df("df: no such file"), None);
    }

    #[test]
    fn system_data_is_the_rest() {
        let mut s = Storage { total: 100, free: 40, documents: Some(10), macos: Some(20), ..Default::default() };
        assert_eq!(s.system_data(), None);
        s.complete = true;
        assert_eq!(s.system_data(), Some(30));
    }

    #[test]
    fn the_startup_disk_is_read() {
        let total = volume_number(unsafe { NSURLVolumeTotalCapacityKey }).unwrap();
        let free = volume_number(unsafe { NSURLVolumeAvailableCapacityForImportantUsageKey }).unwrap();
        assert!(total > 0 && free <= total);
        assert!(volume_name().is_some_and(|n| !n.is_empty()));
    }

    /// Reads the real disk: `cargo test --release count_this_mac -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn count_this_mac() {
        let started = std::time::Instant::now();
        let job = Job::default();
        count(&job, false);
        let s = job.data.lock().unwrap();
        println!("{:.1?} {s:#?}\nsystem data: {:?}", started.elapsed(), s.system_data());
        assert!(s.complete);
    }

    #[test]
    fn usage_skips_folders_and_counts_hard_links_once() {
        let dir = rules::home().join(format!("Library/Caches/cleaner-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("skipped")).unwrap();
        std::fs::write(dir.join("a"), vec![1u8; 1 << 20]).unwrap();
        std::fs::hard_link(dir.join("a"), dir.join("b")).unwrap();
        std::fs::write(dir.join("skipped/c"), vec![1u8; 1 << 20]).unwrap();
        let go = AtomicBool::new(false);
        let size = usage(&[dir.clone()], &[dir.join("skipped")], &go);
        let cancelled = usage(&[dir.clone()], &[], &AtomicBool::new(true));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!((1 << 20..2 << 20).contains(&size.unwrap()));
        assert_eq!(cancelled, None);
    }
}
