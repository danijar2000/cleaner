//! Quiet self-update from GitHub releases. While the window is open the newest release is found,
//! downloaded (over several starts if need be), checked and laid out next to the app; it takes the app's place when the window is
//! closed, so the next start runs the new version. Never while the app runs: macOS checks the
//! running program (Full Disk Access) against the file it was started from.
//!
//! Only github.com pages and release downloads are used, not the API, so its hourly limit never bites.
//! A release is only trusted with a signature made by the key of this project, which is not on GitHub's
//! pages: whoever can publish a release there still can't get it installed.
//! The work is done by tools every Mac has: curl, shasum, openssl, ditto, codesign, plutil. What curl downloads
//! is not marked as quarantined, so the new version opens without the Gatekeeper warning.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

const RELEASES: &str = "https://github.com/danijar2000/cleaner/releases";
/// Made by .github/workflows/release.yml, together with `<name>.sha256` and `<name>.sig`.
const ARCHIVE: &str = "Cleaner-macos.zip";
/// The public half of the key that signs releases, made by update-key.sh. Empty until then: no updates.
const KEY: &str = include_str!("../assets/update-key.pem");
const APP: &str = "Cleaner.app";
const BUNDLE_ID: &str = "local.cleaner";
/// Folder next to the app where the new version waits. On the same disk, so the swap is two renames.
const STAGING: &str = ".Cleaner-update";
const FIRST_CHECK: Duration = Duration::from_secs(5);
const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 3600);

/// The new version, checked and ready to take the place of the app.
static READY: Mutex<Option<PathBuf>> = Mutex::new(None);
/// The tool running now (0 for none), stopped when the app closes.
static TOOL: AtomicU32 = AtomicU32::new(0);
static CLOSING: AtomicBool = AtomicBool::new(false);

type Result<T> = std::result::Result<T, String>;

/// Checks for a new version now and then until the app is closed. Does nothing for a build that is not
/// an installed app: one run by cargo, or lying in the project's dist folder.
pub fn spawn() {
    if KEY.trim().is_empty() {
        return;
    }
    let Some(app) = std::env::current_exe().ok().and_then(|exe| installed_app(&exe)) else { return };
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_CHECK);
        loop {
            // Quiet on purpose: no network or no write access is not the user's problem.
            if let Err(e) = check(&app) {
                eprintln!("update: {e}");
            }
            if READY.lock().unwrap().is_some() {
                return;
            }
            std::thread::sleep(CHECK_INTERVAL);
        }
    });
}

/// Called when the app closes: puts the waiting version in its place. A download that is not finished
/// is stopped, and goes on from there at the next start.
pub fn install_on_exit() {
    CLOSING.store(true, Ordering::SeqCst);
    let tool = TOOL.load(Ordering::SeqCst);
    if tool != 0 {
        let _ = Command::new("/bin/kill").arg(tool.to_string()).status();
    }
    let Some(new) = READY.lock().unwrap().take() else { return };
    let Some(app) = std::env::current_exe().ok().and_then(|exe| installed_app(&exe)) else { return };
    if let Err(e) = swap(&new, &app) {
        eprintln!("update: {e}");
    }
}

/// The .app this program runs from, if it is one that may be replaced.
fn installed_app(exe: &Path) -> Option<PathBuf> {
    let app = exe.ancestors().find(|a| a.extension().is_some_and(|e| e == "app"))?;
    let folder = app.parent()?;
    // macOS runs a quarantined app from a random read-only copy: that is not the real place.
    let translocated = app.components().any(|c| c.as_os_str() == "AppTranslocation");
    let in_project = folder.parent().is_some_and(|p| p.join("Cargo.toml").is_file());
    (!translocated && !in_project).then(|| app.to_path_buf())
}

fn check(app: &Path) -> Result<()> {
    let version = latest_version()?;
    if !is_newer(&version, env!("CARGO_PKG_VERSION")) {
        return Ok(());
    }
    let staging = app.parent().ok_or("the app has no folder")?.join(STAGING);
    // Made before downloading: without write access here there is no point in it.
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir(&staging).map_err(|e| format!("cannot write next to the app: {e}"))?;
    match prepare(&staging, app, &version) {
        Ok(new) => {
            *READY.lock().unwrap() = Some(new);
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            Err(format!("{version}: {e}"))
        }
    }
}

/// The version of the newest release, read from where github.com redirects /releases/latest.
fn latest_version() -> Result<String> {
    let url = run(
        Command::new("/usr/bin/curl")
            .args(["-fsSIL", "--proto", "=https", "--max-time", "30", "-o", "/dev/null", "-w", "%{url_effective}"])
            .arg(format!("{RELEASES}/latest")),
    )?;
    version_in(&url).ok_or_else(|| format!("no release in {url}"))
}

fn version_in(url: &str) -> Option<String> {
    let version = url.trim().rsplit_once("/tag/v")?.1;
    numbers(version).map(|_| version.to_string())
}

fn numbers(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.split('.').map(|p| p.parse().ok());
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

fn is_newer(version: &str, than: &str) -> bool {
    matches!((numbers(version), numbers(than)), (Some(a), Some(b)) if a > b)
}

/// Downloads `version`, unpacks it into `staging`, and returns the app once it is proven good.
fn prepare(staging: &Path, app: &Path, version: &str) -> Result<PathBuf> {
    let archive = download(version)?;
    run(Command::new("/usr/bin/ditto").args(["-x", "-k"]).arg(&archive).arg(staging))?;
    let new = staging.join(APP);
    verify(&new, app, version)?;
    if let Some(folder) = archive.parent() {
        let _ = std::fs::remove_dir_all(folder);
    }
    Ok(new)
}

/// Downloads the archive of `version` into the caches folder, going on with a part that is there.
fn download(version: &str) -> Result<PathBuf> {
    let home = std::env::var_os("HOME").ok_or("no home folder")?;
    let updates = Path::new(&home).join("Library/Caches").join(BUNDLE_ID).join("update");
    let folder = updates.join(version);
    if !folder.is_dir() {
        // Parts of older versions are of no use any more.
        let _ = std::fs::remove_dir_all(&updates);
        std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    let sum = format!("{ARCHIVE}.sha256");
    let fetch = |name: &str, options: &[&str]| {
        run(Command::new("/usr/bin/curl")
            .args(["-fsSL", "--proto", "=https", "--connect-timeout", "30", "--max-time", "1800"])
            .args(options)
            .arg("-o")
            .arg(folder.join(name))
            .arg(format!("{RELEASES}/download/v{version}/{name}")))
    };
    let archive = folder.join(ARCHIVE);
    let whole = || run(Command::new("/usr/bin/shasum").args(["-a", "256", "-c", &sum]).current_dir(&folder));
    fetch(&sum, &[])?;
    if whole().is_err() {
        fetch(ARCHIVE, &["-C", "-"])?;
        if let Err(e) = whole() {
            // Not a part of this archive after all: the next check starts afresh.
            let _ = std::fs::remove_file(&archive);
            return Err(e);
        }
    }
    let signature = format!("{ARCHIVE}.sig");
    fetch(&signature, &[])?;
    signed(&archive, &folder.join(signature), KEY)?;
    Ok(archive)
}

/// An error unless `signature` was made for `file` by the owner of `key`.
fn signed(file: &Path, signature: &Path, key: &str) -> Result<()> {
    let key_file = signature.with_extension("pem");
    std::fs::write(&key_file, key).map_err(|e| format!("{}: {e}", key_file.display()))?;
    let mut openssl = Command::new("/usr/bin/openssl");
    openssl.args(["dgst", "-sha256", "-verify"]).arg(&key_file).arg("-signature").arg(signature).arg(file);
    run(&mut openssl).map(|_| ()).map_err(|e| format!("the signature is wrong: {e}"))
}

/// The new app must be what it says, whole, signed as the current one is, and start on this Mac.
fn verify(new: &Path, app: &Path, version: &str) -> Result<()> {
    let plist = new.join("Contents/Info.plist");
    for (key, wanted) in [("CFBundleIdentifier", BUNDLE_ID), ("CFBundleShortVersionString", version)] {
        let found = run(Command::new("/usr/bin/plutil").args(["-extract", key, "raw"]).arg(&plist))?;
        if found.trim() != wanted {
            return Err(format!("{key} is {}, not {wanted}", found.trim()));
        }
    }
    let mut codesign = Command::new("/usr/bin/codesign");
    codesign.args(["--verify", "--strict", "--deep"]);
    let signed_as = run(Command::new("/usr/bin/codesign").args(["-d", "-r-"]).arg(app))?;
    if let Some(requirement) = requirement(&signed_as) {
        codesign.arg(format!("-R={requirement}"));
    }
    run(codesign.arg(new))?;
    // Prints the built-in rules and ends, without opening a window.
    run(Command::new(new.join("Contents/MacOS/Cleaner")).args(["rules", "builtin"]))?;
    Ok(())
}

/// What the next version's signature must meet to count as the same app, from `codesign -d -r-`.
/// `None` for an ad-hoc signature: it only names the hash of that one build.
fn requirement(output: &str) -> Option<&str> {
    let requirement = output.lines().find_map(|l| l.split_once("designated => "))?.1.trim();
    (!requirement.starts_with("cdhash")).then_some(requirement)
}

/// Replaces `app` with `new`, which lies in the staging folder. If that fails the old app stays.
fn swap(new: &Path, app: &Path) -> Result<()> {
    let staging = new.parent().ok_or("no staging folder")?;
    if !new.is_dir() {
        return Err("the new version is gone".into());
    }
    let old = staging.join("old.app");
    std::fs::rename(app, &old).map_err(|e| format!("cannot move the old version: {e}"))?;
    if let Err(e) = std::fs::rename(new, app) {
        std::fs::rename(&old, app).map_err(|e| format!("cannot put the old version back: {e}"))?;
        return Err(format!("cannot move the new version: {e}"));
    }
    let _ = std::fs::remove_dir_all(staging);
    Ok(())
}

/// Longest a tool may run; curl has shorter limits of its own.
const TOOL_TIMEOUT: Duration = Duration::from_secs(1900);

/// Runs a tool and returns what it printed; an error if it failed or hung.
fn run(command: &mut Command) -> Result<String> {
    let name = command.get_program().to_string_lossy().into_owned();
    if CLOSING.load(Ordering::SeqCst) {
        return Err("the app is closing".into());
    }
    let child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{name}: {e}"))?;
    let (pid, done) = (child.id(), std::sync::Arc::new(AtomicBool::new(false)));
    TOOL.store(pid, Ordering::SeqCst);
    let watched = done.clone();
    std::thread::spawn(move || {
        let deadline = Instant::now() + TOOL_TIMEOUT;
        while !watched.load(Ordering::SeqCst) {
            if Instant::now() >= deadline {
                let _ = Command::new("/bin/kill").args(["-9", &pid.to_string()]).status();
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    });
    let output = child.wait_with_output();
    done.store(true, Ordering::SeqCst);
    TOOL.store(0, Ordering::SeqCst);
    let output = output.map_err(|e| format!("{name}: {e}"))?;
    if !output.status.success() {
        return Err(format!("{name}: {} {}", output.status, String::from_utf8_lossy(&output.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cleaner-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn app(path: &Path, text: &str) {
        std::fs::create_dir_all(path).unwrap();
        std::fs::write(path.join("version"), text).unwrap();
    }

    #[test]
    fn versions_are_compared_by_number() {
        assert!(is_newer("0.10.0", "0.9.9") && is_newer("1.0.0", "0.10.0") && is_newer("0.1.1", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.1.0") && !is_newer("0.1.0", "0.2.0") && !is_newer("junk", "0.1.0"));
    }

    #[test]
    fn the_version_is_read_from_the_release_page() {
        assert_eq!(version_in("https://github.com/x/y/releases/tag/v0.1.0").as_deref(), Some("0.1.0"));
        assert_eq!(version_in("https://github.com/x/y/releases"), None);
        assert_eq!(version_in("https://github.com/x/y/releases/tag/v1/../../z"), None);
    }

    /// The archive name is written twice: here and in the workflow that builds it.
    #[test]
    fn the_workflow_builds_what_the_updater_asks_for() {
        let workflow = include_str!("../.github/workflows/release.yml");
        assert!(workflow.contains(&format!("--keepParent {APP} {ARCHIVE}")));
        assert!(workflow.contains(&format!("> {ARCHIVE}.sha256")));
        assert!(workflow.contains(&format!("-out {ARCHIVE}.sig {ARCHIVE}")));
        assert!(include_str!("../bundle.sh").contains(&format!("<string>{BUNDLE_ID}</string>")));
    }

    #[test]
    fn only_an_installed_app_is_replaced() {
        let exe = "Cleaner.app/Contents/MacOS/Cleaner";
        let find = |folder: &str| installed_app(&Path::new(folder).join(exe));
        assert_eq!(find("/Applications"), Some(PathBuf::from("/Applications/Cleaner.app")));
        assert_eq!(find("/private/var/folders/x/T/AppTranslocation/1-2/d"), None);
        assert_eq!(find(concat!(env!("CARGO_MANIFEST_DIR"), "/dist")), None);
        assert_eq!(installed_app(Path::new("/x/target/release/cleaner")), None);
    }

    #[test]
    fn a_certificate_must_stay_the_same() {
        let real = "designated => identifier \"local.cleaner\" and anchor apple generic\n";
        assert_eq!(requirement(real), Some("identifier \"local.cleaner\" and anchor apple generic"));
        assert_eq!(requirement("# designated => cdhash H\"64c4\" or cdhash H\"09d4\"\n"), None);
    }

    #[test]
    fn only_the_right_key_signs() {
        let dir = temp("sign");
        let openssl = |args: &[&str]| run(Command::new("/usr/bin/openssl").args(args).current_dir(&dir)).unwrap();
        for name in ["ours", "other"] {
            openssl(&["ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", name]);
        }
        std::fs::write(dir.join("file"), "one").unwrap();
        openssl(&["dgst", "-sha256", "-sign", "ours", "-out", "file.sig", "file"]);
        let check = |key: &str| signed(&dir.join("file"), &dir.join("file.sig"), key);
        let (ours, other) = (openssl(&["ec", "-in", "ours", "-pubout"]), openssl(&["ec", "-in", "other", "-pubout"]));
        assert_eq!(check(&ours), Ok(()));
        assert!(check(&other).is_err() && check("").is_err());
        std::fs::write(dir.join("file"), "two").unwrap();
        assert!(check(&ours).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_app_is_swapped() {
        let dir = temp("swap");
        let (current, new) = (dir.join(APP), dir.join(STAGING).join(APP));
        app(&current, "one");
        app(&new, "two");
        swap(&new, &current).unwrap();
        assert_eq!(std::fs::read_to_string(current.join("version")).unwrap(), "two");
        assert!(!dir.join(STAGING).exists());
        // Nothing waiting: the app stays as it is.
        assert!(swap(&new, &current).is_err());
        assert_eq!(std::fs::read_to_string(current.join("version")).unwrap(), "two");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_failing_tool_is_an_error() {
        assert_eq!(run(Command::new("/bin/echo").arg("hi")).as_deref(), Ok("hi\n"));
        assert!(run(&mut Command::new("/usr/bin/false")).is_err());
        assert!(run(&mut Command::new("/missing")).is_err());
    }
}
