//! Prompt for an AI assistant (e.g. Claude Code) that reviews and extends the rules.

use crate::{cli, i18n, rules};

const TEMPLATE: &str = r#"You are helping maintain the cleanup rules of "Cleaner", a macOS app on this Mac that finds caches, logs and build artifacts that are safe to delete. Work slowly and carefully. Talk to me in {LANGUAGE}.

## Where things are
- Rules file to edit: {RULES}
- The rules format is documented in the comments at the top of that file.
- The app has a rules CLI. It never deletes anything:
    "{EXE}" rules help
    "{EXE}" rules check   [--file F]       validate: syntax, protected folders, categories
    "{EXE}" rules test    [--file F]       dry-run scan: what would be offered, largest first
    "{EXE}" rules explain PATH [--file F]  which rule offers PATH, or why not
    "{EXE}" rules builtin                  the rules shipped with the current app version
    "{EXE}" rules reset                    back up the rules file and restore the built-in rules
    "{EXE}" rules merged                   note that the file was compared with the built-in rules

## Goal
Improve the rules for the apps and tools that are actually installed and used on this Mac:
1. Missing: find caches, logs and build artifacts that the current rules do NOT offer, but that are safe to delete because they are recreated automatically (possibly by downloading again).
2. Dangerous: find anything the current rules DO offer that is not safe to delete (user data, settings, databases, credentials, unsynced work, anything expensive or impossible to recreate) and fix or remove those rules.
3. Outdated: compare with `rules builtin` and bring over new rules and corrections from the current app version. When that is done, run `rules merged`.

## How to work
1. Read the rules file. Run `rules check` and `rules test` and note what is offered today.
2. Look around without hurrying: installed apps (/Applications, ~/Applications, `brew list`), ~/Library/Caches, ~/Library/Application Support, ~/Library/Containers/*/Data/Library/Caches, ~/Library/Group Containers, ~/Library/Logs, hidden tool folders in ~ (~/.npm, ~/.gradle, ~/.cache, ...), developer tools and project folders. Use `du -sh` to find what is big.
3. For every candidate decide, from what you know about that app or tool, whether it is a cache that is safe to delete. If unsure, leave it out and tell me. Use `rules explain PATH` to check whether and why a path is offered.
4. Before the first edit, copy the rules file to a backup next to it. Then edit it: prefer specific paths over broad globs, put specific rules before generic ones, use only the categories listed in the file, keep the comments.
5. After editing, `rules check` must report no errors. Run `rules test` again and compare with step 1.
6. Report: what you added, changed and removed, and why; how much more space would be offered; what you left out because you were unsure.

## Rules you must follow
- Never delete, move or modify any file other than the rules file and its backup. Do not clean anything yourself: only the app deletes, and only after I confirm.
- Never offer documents, photos, mail, messages, keychains, browser profiles/history/cookies/passwords, app databases, iCloud or cloud-storage folders, VM or container disks (Docker, OrbStack, Parallels, UTM), iOS backups, simulator devices, Xcode archives, or anything in the protected list printed by `rules check`. The app blocks protected folders anyway, but do not rely on that.
- Docker is handled by the [docker] section alone (unused images, the build cache, and unused volumes, which the app marks as possibly holding data and never selects by itself); do not run docker commands that remove anything.
- An app's cache folder is usually safe to delete; its Application Support folder usually is NOT — only specific cache subfolders inside it are.
- Build artifacts inside projects must be tied to a marker file next to them (e.g. node_modules next to package.json).
- Do not read the contents of personal files; folder names and sizes are enough.
"#;

pub fn prompt() -> String {
    let rules_path = rules::ensure_user_rules()
        .unwrap_or_else(|_| rules::user_rules_path())
        .display()
        .to_string();
    TEMPLATE
        .replace("{LANGUAGE}", i18n::language_name())
        .replace("{RULES}", &rules_path)
        .replace("{EXE}", &cli::exe_path())
}
