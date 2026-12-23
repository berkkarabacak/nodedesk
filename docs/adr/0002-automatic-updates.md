# ADR 0002: Automatic updates on Windows

- Status: Accepted
- Date: 2026-12-23

## Context

NodeDesk is installed on many PCs that nobody wants to update by hand. An
updater for a remote desktop app can run code on all of them, so what it
installs has to be proven, and it must not end a session.

## Decision

- One manifest, `latest.json`, on a fixed GitHub release named `updates`. The
  publish workflow replaces it last, after the release itself is public.
- Setup files are signed with a minisign key. The public half is compiled into
  the app. The private half is used only in the publish job, never in builds
  or pull requests. The signed comment names the version, so an older release
  cannot be announced as a new one.
- The app installs when it is closed or the PC has been left alone. Sessions,
  transfers and voice control block it. Three failed attempts stop retries.
- The manifest, keys and signatures use the formats of Tauri's updater.

## Alternatives

- **`tauri-plugin-updater`** keeps the whole setup file in memory and starts
  over after an interruption. The file is about 425 MB because it works
  offline. NodeDesk writes it to disk and resumes instead. The shared formats
  keep a later switch possible.
- **Checksums only** would trust whoever can edit a release.

## Consequences

- Losing the private key means installing by hand on every PC once more.
- Versions before 1.9 have no updater and need one manual installation.
- A published update cannot be called back. A fix is a higher version.
