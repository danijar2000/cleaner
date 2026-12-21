# Cleaner

Frees disk space on a Mac. Cleaner finds caches, logs and build leftovers
that programs create again when they need them, shows how much each takes, and
deletes the ones you choose. Nothing is deleted until you confirm, and by
default it goes to the Trash.

<p align="center"><img src="docs/screenshot.png" width="700" alt="Cleaner: a list of found caches with their sizes, and a Delete button"></p>

Needs macOS 12 or newer, Apple silicon or Intel.

## Install

Paste this into Terminal. It downloads the latest release, puts it into
Applications and opens it:

```sh
curl -fL -o /tmp/Cleaner-macos.zip https://github.com/danijar2000/cleaner/releases/latest/download/Cleaner-macos.zip && rm -rf /Applications/Cleaner.app && ditto -x -k /tmp/Cleaner-macos.zip /Applications && open /Applications/Cleaner.app
```

Or download `Cleaner-macos.zip` from the
[latest release](https://github.com/danijar2000/cleaner/releases/latest),
unpack it and move `Cleaner.app` to **Applications**. An app downloaded with a
browser is stopped by macOS the first time, see below.

### "Cleaner" Not Opened

macOS says *Apple could not verify "Cleaner" is free of malware*. It says so
about every app downloaded with a browser that was not sent to Apple for a
check, which takes a paid developer account. To open Cleaner anyway:

1. Press **Done**, not **Move to Trash**.
2. Open **System Settings → Privacy & Security** and scroll down to
   **Security**.
3. Press **Open Anyway** next to the message about Cleaner, and confirm.

Or do the same in Terminal:

```sh
xattr -dr com.apple.quarantine /Applications/Cleaner.app
```

### Full Disk Access

Optional. Cleaner works without it, but macOS then hides some folders from
it: the caches of Safari and other Apple apps, the data of some other apps,
and the size of the Trash. To see them too, press **Grant Full Disk Access** in
the app and switch Cleaner on in the list.

After an update macOS takes Cleaner for a new app. If it asks again, remove
Cleaner from that list with **−** and add it again.

## Release

Work goes to `develop`. To release, raise `version` in `Cargo.toml` (and
`Cargo.lock`) and merge `develop` into `main`: GitHub Actions runs the tests,
builds the app and publishes the release.
