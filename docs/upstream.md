# Included software

NodeDesk contains libraries that other people wrote. Every build collects their names, licences and copyright lines in a list that is part of the setup file and of the phone app. [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md) names the most important ones and what no list can collect by itself, such as voice control. People find all of this under **Licences** in the settings of the PC app and under **About NodeDesk → Included software** on the phone. They do not appear anywhere else in the apps.

## Before adding a library

- Its licence must fit GPL-3.0-only: MIT, Apache-2.0, BSD, ISC, Zlib, MPL-2.0 and GPL-3.0-or-later are fine. Ask in an issue about any other. The libraries of Google that sign a phone in are the only exception.
- It must work without a separate installation, account or service for the person who uses NodeDesk.
- It must not show its own name, windows or notifications.

## Before every release

- [ ] `LIBRARIES.txt` in the setup file and **Included software** in the phone app list every library, and THIRD_PARTY_NOTICES.md names everything that did not come from a package manager
- [ ] The setup file and the phone app contain the notices and the GPL-3.0 text
- [ ] The source of this exact version is public, and the release links to it
- [ ] `cargo audit` and `npm audit` report nothing that must be fixed

## History

Version 1 shipped or downloaded separate streaming and network programs. Version 2 does not contain any of them ([ADR 0002](adr/0002-own-engine.md)).
