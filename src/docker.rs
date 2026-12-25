//! Unused images and the build cache of Docker (OrbStack, Docker Desktop, ...). They are inside the disk of a
//! virtual machine, not among the files of this Mac, so the `docker` command finds and removes them.
//!
//! Containers are never offered. Volumes can hold data: only those with a name that no container uses are, and
//! the app doesn't select them by itself.

use crate::rules;
use std::io::Read;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const SCAN_TIMEOUT: Duration = Duration::from_secs(60);
const DELETE_TIMEOUT: Duration = Duration::from_secs(600);
/// One line for each image, each volume and each record of the build cache.
const USAGE: &str = "{{range .Images}}image|{{.Containers}}|{{.ID}}|{{.UniqueSize}}{{println}}{{end}}\
                     {{range .BuildCache}}cache|{{.InUse}}|{{.Shared}}|{{.Size}}{{println}}{{end}}\
                     {{range .Volumes}}volume|{{.Links}}|{{.Name}}|{{.Size}}{{println}}{{end}}";
/// All names of the images: the usage has only one for each.
const NAMES: &str = "name|{{.ID}}|{{.Repository}}|{{.Tag}}";

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// `names` are its tags; an image without any is removed by its id.
    Image { id: String, names: Vec<String> },
    BuildCache,
    Volume(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub target: Target,
    /// What removing it alone frees: layers used by other images stay.
    pub size: u64,
}

impl Found {
    /// Shown in place of a path.
    pub fn label(&self) -> String {
        match &self.target {
            Target::Image { id, names } if names.is_empty() => id.trim_start_matches("sha256:").chars().take(12).collect(),
            Target::Image { names, .. } => names.join(", "),
            Target::BuildCache => "docker builder prune".into(),
            Target::Volume(name) => name.clone(),
        }
    }
}

/// Docker running on this Mac.
#[derive(Debug, Clone)]
pub struct Engine {
    program: PathBuf,
    host: String,
}

impl Engine {
    /// `None` if there is no Docker, or it is not running: it is not started just to look into it.
    /// An engine on another computer (a context with ssh:// or tcp://) is left alone.
    pub fn local(cancel: &AtomicBool) -> Option<Self> {
        let home = rules::home();
        // An app doesn't get the PATH of the shell.
        let program = [
            home.join(".orbstack/bin/docker"),
            "/usr/local/bin/docker".into(),
            "/opt/homebrew/bin/docker".into(),
            home.join(".docker/bin/docker"),
            "/Applications/Docker.app/Contents/Resources/bin/docker".into(),
        ]
        .into_iter()
        .find(|p| p.is_file())?;
        let mut context = Command::new(&program);
        context.args(["context", "inspect", "--format", "{{.Endpoints.docker.Host}}"]);
        let host = run(context, SCAN_TIMEOUT, cancel).ok()?.trim().to_string();
        UnixStream::connect(host.strip_prefix("unix://")?).ok()?;
        Some(Self { program, host })
    }

    /// The host is always given, so that a changed context can't lead to another computer.
    fn docker(&self, args: &[&str]) -> Command {
        let mut command = Command::new(&self.program);
        command.env_remove("DOCKER_CONTEXT").env_remove("BUILDX_BUILDER").args(["--host", &self.host]).args(args);
        command
    }

    pub fn find(&self, rules: &rules::Docker, cancel: &AtomicBool) -> Result<Vec<Found>, String> {
        let usage = run(self.docker(&["system", "df", "-v", "--format", USAGE]), SCAN_TIMEOUT, cancel)?;
        let names = run(self.docker(&["image", "ls", "--no-trunc", "--format", NAMES]), SCAN_TIMEOUT, cancel)?;
        let mut found = parse(&usage, &names);
        found.retain(|f| match f.target {
            Target::Image { .. } => rules.unused_images,
            Target::BuildCache => rules.build_cache,
            Target::Volume(_) => rules.unused_volumes,
        });
        Ok(found)
    }

    /// Nothing is forced: Docker itself refuses to remove an image or a volume that a container uses by now.
    pub fn delete(&self, target: &Target, cancel: &AtomicBool) -> Result<(), String> {
        let (id, names) = match target {
            Target::BuildCache => {
                return run(self.docker(&["builder", "prune", "--all", "--force"]), DELETE_TIMEOUT, cancel).map(drop);
            }
            Target::Volume(name) => {
                return match run(self.docker(&["volume", "rm", name]), DELETE_TIMEOUT, cancel) {
                    Err(e) if !e.to_lowercase().contains("no such volume") => Err(e),
                    _ => Ok(()),
                };
            }
            Target::Image { id, names } => (id, names),
        };
        let id_of = |name: &str| {
            let inspect = self.docker(&["image", "inspect", "--format", "{{.Id}}", name]);
            run(inspect, SCAN_TIMEOUT, cancel).map(|out| out.trim().to_string())
        };
        // A tag can belong to a newer image since the scan.
        let mut remove: Vec<&str> = names.iter().map(String::as_str).filter(|n| id_of(n).as_ref() == Ok(id)).collect();
        if remove.is_empty() {
            match id_of(id) {
                Ok(_) => remove.push(id),
                Err(e) if e.to_lowercase().contains("no such image") => return Ok(()), // already gone
                Err(e) => return Err(e),
            }
        }
        let mut args = vec!["image", "rm"];
        args.extend(remove);
        run(self.docker(&args), DELETE_TIMEOUT, cancel)?;
        // With a name given to it since the scan the image is still there, and nothing is freed.
        if id_of(id).is_ok() { Err("the image has got another name, scan again".into()) } else { Ok(()) }
    }
}

/// Output of the command; an error if it fails, takes too long or is cancelled.
fn run(mut command: Command, timeout: Duration, cancel: &AtomicBool) -> Result<String, String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    fn read(mut pipe: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            String::from_utf8_lossy(&bytes).into_owned()
        })
    }
    let out = child.stdout.take().map(read);
    let err = child.stderr.take().map(read);
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        let cancelled = cancel.load(Ordering::Relaxed);
        if cancelled || started.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(if cancelled { "cancelled" } else { "docker does not answer" }.into());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let text = |reader: Option<std::thread::JoinHandle<String>>| reader.and_then(|r| r.join().ok()).unwrap_or_default();
    let (out, err) = (text(out), text(err));
    if status.success() { Ok(out) } else { Err(err.trim().to_string()) }
}

fn parse(usage: &str, names: &str) -> Vec<Found> {
    let names_of = |id: &str| -> Vec<String> {
        let name = |line: &str| match line.split('|').collect::<Vec<_>>()[..] {
            ["name", i, repository, tag] if i == id && repository != "<none>" && tag != "<none>" => {
                Some(format!("{repository}:{tag}"))
            }
            _ => None,
        };
        // Docker lists them in any order.
        let mut names: Vec<String> = names.lines().filter_map(name).collect();
        names.sort();
        names
    };
    let mut found: Vec<Found> = Vec::new();
    let mut cache = 0;
    for line in usage.lines() {
        match line.split('|').collect::<Vec<_>>()[..] {
            // Stopped containers count too: they can be started again.
            ["image", "0", id, size] => {
                let Some(size) = parse_size(size) else { continue };
                let target = Target::Image { id: id.into(), names: names_of(id) };
                if !found.iter().any(|f| f.target == target) {
                    found.push(Found { target, size });
                }
            }
            // Shared records are layers of images: they stay.
            ["cache", "false", "false", size] => cache += parse_size(size).unwrap_or(0),
            // One without a name was made for a single container, nobody can tell what is in it.
            ["volume", "0", name, size] if !(name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())) => {
                let Some(size) = parse_size(size) else { continue };
                found.push(Found { target: Target::Volume(name.into()), size });
            }
            _ => {}
        }
    }
    if cache > 0 {
        found.push(Found { target: Target::BuildCache, size: cache });
    }
    found
}

/// "92.34MB", as Docker writes sizes: in decimal units.
fn parse_size(text: &str) -> Option<u64> {
    let digits = text.find(|c: char| !c.is_ascii_digit() && c != '.')?;
    let unit = match text[digits..].trim() {
        "B" => 1.0,
        "kB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        _ => return None,
    };
    Some((text[..digits].parse::<f64>().ok()? * unit) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(parse_size("92.34MB"), Some(92_340_000));
        assert_eq!(parse_size("4.678kB"), Some(4_678));
        assert_eq!(parse_size("0B"), Some(0));
        assert_eq!(parse_size("N/A"), None);
    }

    #[test]
    fn only_unused_images_and_free_cache_are_found() {
        let usage = "image|0|sha256:aa|27kB\nimage|2|sha256:bb|1GB\nimage|0|sha256:aa|27kB\n\
                     image|N/A|sha256:cc|1GB\nimage|0|sha256:0123456789abcdef|5MB\n\
                     cache|false|false|2GB\ncache|false|true|4GB\ncache|true|false|8GB\ncache|false|false|1GB\n\
                     volume|0|target|3GB\nvolume|1|database|1GB\nvolume|N/A|other|1GB\n";
        let usage = &format!("{usage}volume|0|{}|1GB\n", "0a".repeat(32));
        let names = "name|sha256:aa|server|v1\nname|sha256:bb|postgres|18\nname|sha256:aa|repo/server|1.0\n\
                     name|sha256:0123456789abcdef|<none>|<none>\n";
        let found = parse(usage, names);
        let got: Vec<_> = found.iter().map(|f| (f.label(), f.size)).collect();
        let want = [
            ("repo/server:1.0, server:v1", 27_000),
            ("0123456789ab", 5_000_000),
            ("target", 3_000_000_000),
            ("docker builder prune", 3_000_000_000),
        ];
        assert_eq!(got, want.map(|(label, size)| (label.to_string(), size)));
    }

    /// Makes an image of its own in the real Docker and removes it: `cargo test real_docker -- --ignored`
    #[test]
    #[ignore]
    fn real_docker() {
        let go = AtomicBool::new(false);
        let rules = rules::Docker::default();
        let engine = Engine::local(&go).expect("Docker is not running");
        let docker = |args: &[&str]| run(engine.docker(args), SCAN_TIMEOUT, &go).unwrap().trim().to_string();
        let others = || {
            let mut found = engine.find(&rules, &go).unwrap();
            found.retain(|f| !f.label().contains("cleaner-test"));
            let mut labels: Vec<String> = found.iter().map(Found::label).collect();
            labels.sort(); // Docker lists volumes in any order
            labels
        };
        let before = others();

        let dir = std::env::temp_dir().join(format!("cleaner-docker-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a"), vec![7u8; 100_000]).unwrap();
        let tar = dir.join("a.tar");
        assert!(Command::new("/usr/bin/tar").arg("-cf").arg(&tar).arg("-C").arg(&dir).arg("a").status().unwrap().success());
        docker(&["import", tar.to_str().unwrap(), "cleaner-test:1"]);
        docker(&["tag", "cleaner-test:1", "cleaner-test:2"]);
        std::fs::remove_dir_all(&dir).unwrap();

        let find = || engine.find(&rules, &go).unwrap().into_iter().find(|f| f.label().contains("cleaner-test"));
        let image = find().expect("the new image is not found");
        assert!(matches!(&image.target, Target::Image { names, .. } if names.len() == 2));

        // The volume is found only while no container uses it, and Docker refuses to remove a used one.
        docker(&["volume", "create", "cleaner-test-volume"]);
        let volume = Target::Volume("cleaner-test-volume".into());
        let volume_found = || engine.find(&rules, &go).unwrap().into_iter().any(|f| f.target == volume);
        assert!(volume_found());
        let container = docker(&["create", "-v", "cleaner-test-volume:/v", "cleaner-test:1", "/a"]);
        assert!(!volume_found());
        assert!(engine.delete(&volume, &go).is_err());
        docker(&["rm", &container]);
        engine.delete(&volume, &go).unwrap();
        assert!(!volume_found());
        engine.delete(&volume, &go).unwrap(); // already gone

        // A container, even one that never ran, makes it used.
        let container = docker(&["create", "cleaner-test:1", "/a"]);
        assert_eq!(find(), None);
        docker(&["rm", &container]);

        // A name given after the scan: the image stays, and that is said.
        docker(&["tag", "cleaner-test:1", "cleaner-test:3"]);
        assert!(engine.delete(&image.target, &go).is_err());
        let image = find().expect("an image with a new name was removed");

        engine.delete(&image.target, &go).unwrap();
        assert_eq!(find(), None);
        engine.delete(&image.target, &go).unwrap(); // already gone
        assert_eq!(others(), before);
    }
}
