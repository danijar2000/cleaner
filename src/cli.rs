//! Command-line interface for maintaining the rules (meant for an AI assistant or a human).
//!
//!   Cleaner rules help                 this text
//!   Cleaner rules path                 path of the active user rules file (created from built-in if missing)
//!   Cleaner rules builtin              print the built-in rules shipped with the app
//!   Cleaner rules check   [--file F]   validate rules: syntax, protected folders, categories
//!   Cleaner rules test    [--file F]   dry-run scan with the rules: what would be offered (deletes nothing)
//!   Cleaner rules explain PATH [--file F]  which rule offers PATH, or why it is not offered
//!   Cleaner rules reset                back up the user rules file and restore the built-in rules
//!   Cleaner rules merged               note that the user rules were compared with the built-in ones
//!   Cleaner rules prompt               print the AI instructions prompt

use crate::rules::{self, Mode, Rules};
use crate::scanner::{self, Progress, display_path, human};
use crate::i18n;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

const HELP: &str = "\
Cleaner rules CLI — nothing here ever deletes files.

  rules path                    Path of the active user rules file (created from the built-in rules if missing).
  rules builtin                 Print the built-in rules shipped with this app version.
  rules check   [--file F]      Validate rules: TOML syntax, protected folders, categories. Exit code 1 on errors.
  rules test    [--file F]      Dry-run scan with the rules and list what would be offered, largest first.
  rules explain PATH [--file F] Show which rule offers PATH, or why it is not offered.
  rules reset                   Back up the user rules file (rules.toml.bak-<time>) and restore the built-in rules.
  rules merged                  Note that the user rules file has been compared with the built-in rules of this
                                version: the app stops reminding of it until they change again.
  rules prompt                  Print the AI instructions prompt (same as the AI instructions button).

Without --file the active rules are used: the user rules file if it exists, otherwise the built-in rules.
Protected folders (never offered, whatever the rules say) are listed by `rules check`.
";

/// Runs the CLI if the arguments ask for it. Returns the process exit code, or None to start the GUI.
pub fn run(args: &[String]) -> Option<i32> {
    let args: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
    match args.as_slice() {
        ["--scan", ..] => Some(test(&[])),
        ["rules", rest @ ..] => Some(rules_cmd(rest)),
        ["help" | "--help" | "-h", ..] => {
            print!("{HELP}");
            Some(0)
        }
        _ => None,
    }
}

fn rules_cmd(args: &[&str]) -> i32 {
    match args {
        ["path", ..] => match rules::ensure_user_rules() {
            Ok(p) => {
                println!("{}", p.display());
                0
            }
            Err(e) => fail(&e.to_string()),
        },
        ["builtin", ..] => {
            print!("{}", rules::DEFAULT_RULES);
            0
        }
        ["check", rest @ ..] => check(rest),
        ["test", rest @ ..] => test(rest),
        ["explain", path, rest @ ..] => explain(path, rest),
        ["reset", ..] => reset(),
        ["merged", ..] => match rules::mark_merged() {
            Ok(()) => {
                println!("Noted: your rules are up to date with the built-in rules of this version.");
                0
            }
            Err(e) => fail(&e.to_string()),
        },
        ["prompt", ..] => {
            print!("{}", crate::ai_prompt::prompt());
            0
        }
        _ => {
            print!("{HELP}");
            if args.is_empty() || args[0] == "help" { 0 } else { 2 }
        }
    }
}

fn fail(msg: &str) -> i32 {
    eprintln!("error: {msg}");
    1
}

/// Rules from `--file F`, or the active rules. Also returns where they came from.
fn load(args: &[&str]) -> Result<(Rules, String), String> {
    if let Some(i) = args.iter().position(|a| *a == "--file") {
        let file = args.get(i + 1).ok_or("--file needs a path")?;
        let path = PathBuf::from(rules::expand(file));
        return Ok((rules::load_file(&path)?, path.display().to_string()));
    }
    let user = rules::user_rules_path();
    rules::refresh_user_rules();
    if user.exists() {
        Ok((rules::load_file(&user)?, user.display().to_string()))
    } else {
        Ok((rules::builtin(), "built-in rules".into()))
    }
}

fn check(args: &[&str]) -> i32 {
    let (rules, source) = match load(args) {
        Ok(r) => r,
        Err(e) => return fail(&format!("invalid rules: {e}")),
    };
    println!("Rules: {source}");
    println!("  {} locations, {} artifacts, min_size_mb = {}", rules.location.len(), rules.artifact.len(), rules.min_size_mb);
    let issues = rules::validate(&rules);
    let errors = issues.iter().filter(|i| i.error).count();
    for i in &issues {
        println!("{} {}", if i.error { "ERROR  " } else { "warning" }, i.text);
    }
    println!("\nProtected folders (never offered, nor what is directly in them, nor a folder containing them):");
    for p in rules::PROTECTED {
        println!("  ~/{p}");
    }
    println!("\nClosed folders (nothing in them is ever offered):");
    for p in rules::SEALED {
        println!("  ~/{p}");
    }
    if errors > 0 {
        println!("\n{errors} error(s).");
        1
    } else {
        println!("\nOK: no errors.");
        0
    }
}

fn test(args: &[&str]) -> i32 {
    let (rules, source) = match load(args) {
        Ok(r) => r,
        Err(e) => return fail(&format!("invalid rules: {e}")),
    };
    eprintln!("Rules: {source}");
    let progress = Arc::new(Progress::default());
    let started = Instant::now();
    scanner::scan(rules, progress.clone());
    let mut items = std::mem::take(&mut *progress.results.lock().unwrap());
    items.sort_by(|a, b| b.size.cmp(&a.size));
    for i in &items {
        println!(
            "{:>10}  {:<14} {:<34} {}",
            human(i.size),
            i18n::category(&i.category),
            i18n::rule_text(&i.name),
            display_path(&i.path)
        );
    }
    let total: u64 = items.iter().map(|i| i.size).sum();
    println!("\n{} items, {} total, {:.1}s", items.len(), human(total), started.elapsed().as_secs_f32());
    for e in progress.errors.lock().unwrap().iter() {
        eprintln!("scan error: {e}");
    }
    0
}

fn explain(path: &str, args: &[&str]) -> i32 {
    let (rules, source) = match load(args) {
        Ok(r) => r,
        Err(e) => return fail(&format!("invalid rules: {e}")),
    };
    let path = PathBuf::from(rules::expand(path));
    let path = std::fs::canonicalize(&path).unwrap_or(path);
    println!("Rules: {source}");
    println!("Path:  {}", path.display());
    if !path.exists() {
        println!("note: path does not exist");
    }
    if rules::is_protected(&path) && rules::is_protected_file(&path) {
        println!("PROTECTED: this is (or contains, or is directly in) protected user data and is never offered.");
        return 0;
    }
    if rules::is_kept(&path) {
        println!("KEPT: this is (or contains) data that only lies among caches and is never offered.");
        return 0;
    }

    let mut found = false;
    for (n, loc) in rules.location.iter().enumerate().filter(|(_, l)| l.is_understood()) {
        for pattern in &loc.paths {
            let Ok(matches) = glob::glob(&rules::expand(pattern)) else { continue };
            for m in matches.flatten() {
                let item = match loc.mode {
                    Mode::Itself if path.starts_with(&m) => Some(m.clone()),
                    Mode::Children if path.starts_with(&m) && path != m => {
                        path.strip_prefix(&m).ok().and_then(|r| r.components().next()).map(|c| m.join(c))
                    }
                    Mode::Files if path.parent() == Some(m.as_path()) => {
                        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase());
                        ext.filter(|e| loc.extensions.iter().any(|x| x.eq_ignore_ascii_case(e))).map(|_| path.clone())
                    }
                    _ => None,
                };
                if let Some(item) = item.as_ref().filter(|i| loc.in_use(i)) {
                    println!("not offered by location \"{}\": {} is in use or newer", loc.name, display_path(item));
                } else if let Some(item) = item {
                    println!(
                        "OFFERED by location #{} \"{}\" (category {}, mode {:?}, pattern \"{}\") as item {}",
                        n + 1,
                        loc.name,
                        loc.category,
                        loc.mode,
                        pattern,
                        display_path(&item)
                    );
                    found = true;
                }
            }
        }
    }
    for ancestor in path.ancestors() {
        let (Some(name), Some(parent)) = (ancestor.file_name(), ancestor.parent()) else { continue };
        let name = name.to_string_lossy();
        let siblings = sibling_names(parent);
        for a in rules.artifact.iter().filter(|a| a.dir == name && a.is_understood()) {
            if !a.offered(ancestor).iter().any(|o| path.starts_with(o)) {
                println!("not offered by artifact \"{}\": only {:?} inside {}", a.name, a.only, display_path(ancestor));
            } else if a.matches(&siblings) {
                println!("OFFERED by artifact \"{}\" (dir \"{}\", markers {:?}) as item {}", a.name, a.dir, a.markers, display_path(ancestor));
                found = true;
            } else {
                println!("not offered by artifact \"{}\": no marker {:?} next to {}", a.name, a.markers, display_path(ancestor));
            }
        }
    }
    if !found {
        println!("NOT OFFERED: no rule matches this path.");
    } else {
        println!("(items smaller than {} MB are hidden; the first matching rule wins)", rules.min_size_mb);
    }
    0
}

fn sibling_names(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default()
}

fn reset() -> i32 {
    let path = rules::user_rules_path();
    if path.exists() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let backup = path.with_extension(format!("toml.bak-{stamp}"));
        if let Err(e) = std::fs::rename(&path, &backup) {
            return fail(&e.to_string());
        }
        println!("Backed up to {}", backup.display());
    }
    match rules::ensure_user_rules() {
        Ok(p) => {
            println!("Restored built-in rules at {}", p.display());
            0
        }
        Err(e) => fail(&e.to_string()),
    }
}

/// Absolute path of this executable, for the AI prompt.
pub fn exe_path() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "Cleaner".into())
}
