# ADR 0004: NodeDesk for Windows updates itself

- Status: Accepted
- Date: 2026-12-24

## Context

NodeDesk runs on many PCs, and nobody wants to update each of them by hand. Some of them have no person in front of them. An updater can run a program on all of these PCs, so it has to be certain where that program comes from, and it must not end a connection or leave a PC that cannot be reached any more.

## Decision

- One small file, `latest.json`, in the GitHub release named `updates` names the newest version. Publishing replaces it last.
- NodeDesk looks at it every 30 minutes (every six hours before 2.0.0-preview.6), so that all PCs of a person soon have the same version, and fetches the setup file in the background ([`update.rs`](../../apps/desktop/src-tauri/src/update.rs)).
- Somebody who does not want to wait presses **Check for updates** in the settings under **About NodeDesk** (since 2.1.2). It is the same look, only now. Then **Update now** installs what was found.
- It runs only a setup file that carries a signature made with the key of the project. The public half is in the app. The signed text names the version, so nobody can announce an old version as a new one.
- It waits until nobody is connected, voice control is off and nobody uses the window.
- The setup closes NodeDesk and opens it again next to the clock, also after a failure. NodeDesk never closes itself for an update. The setup keeps the PC awake until NodeDesk does it again.
- If the PC goes off in the middle, Windows runs the setup again after the next sign-in. If only a part of the files was replaced, NodeDesk notices it and repeats the installation.
- After three failures with the same file it stops and tells the person in the window.

## Alternatives

- **The updater plugin of Tauri** keeps the whole file in memory, begins again after an interruption and decides nothing about when to install. NodeDesk uses the same formats, so a change to it stays possible.
- **Only checksums** would trust everybody who can change a release.

## Consequences

- If the private half of the key is lost, every PC needs one installation by hand.
- An update can only be called back from PCs that have not installed it yet ([how](../releases.md#steps)). For the others, the way to repair it is a higher version.
- GitHub sees the internet address of every PC that asks for updates, and nothing else.
- The phone app offers its new versions since 2.0.0-preview.13, see [ADR 0005](0005-phone-updates.md).
