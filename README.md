# Cleaner

A macOS app that finds caches, logs and build leftovers that programs create
again on their own, shows how much space they take, and deletes what you
choose. Nothing is deleted without your confirmation, and by default it goes
to the Trash.

Needs macOS 12 or newer, Apple silicon or Intel.

## Install

1. Download `Cleaner-macos.zip` from the
   [latest release](https://github.com/danijar2000/cleaner/releases/latest)
   and unpack it.
2. Move `Cleaner.app` to **Applications**.
3. Open it. The first time macOS stops it, see below.

### "Cleaner" Not Opened

macOS says *Apple could not verify "Cleaner" is free of malware*. It says so
about every downloaded app that was not sent to Apple for a check, which takes
a paid developer account. To open Cleaner anyway:

1. Press **Done**, not **Move to Trash**.
2. Open **System Settings → Privacy & Security** and scroll down to
   **Security**.
3. Press **Open Anyway** next to the message about Cleaner, and confirm.

Or do the same with one command in Terminal:

```sh
xattr -dr com.apple.quarantine /Applications/Cleaner.app
```

This is needed once. Updates that Cleaner installs itself open without it.

To be sure the file is the one built here, compare its checksum with
`Cleaner-macos.zip.sha256` from the same release:

```sh
shasum -a 256 ~/Downloads/Cleaner-macos.zip
```

### Full Disk Access

Without it some caches cannot be seen. Press **Grant Full Disk Access** in the
app and switch Cleaner on in the list. After an update macOS takes Cleaner for
a new app: if the app asks again, remove Cleaner from that list with **−** and
add it again.

## Updates

While it is open, Cleaner looks for a new release on GitHub: soon after the
start and then every six hours. It downloads a new version in the background,
checks it, and puts it in place when you close the window. The next start runs
the new version. A download cut short goes on at the next start.

It needs to be able to write to the folder the app is in. A copy signed with a
certificate, such as one you built yourself, is only updated to a version
signed with the same one.

## Rules

What may be offered for deletion is described in `rules.toml`. The **Rules**
button opens your own copy, `~/Library/Application Support/Cleaner/rules.toml`.
The same can be done from Terminal; nothing there deletes files:

```sh
/Applications/Cleaner.app/Contents/MacOS/Cleaner rules help
```

## Build

Needs Rust.

```sh
./bundle.sh            # makes dist/Cleaner.app
./bundle.sh --install  # and copies it to /Applications
```

## Release

Work goes to `develop`. To release, raise `version` in `Cargo.toml` (and
`Cargo.lock`) and merge `develop` into `main`: GitHub Actions runs the tests,
builds the app and publishes the release.
