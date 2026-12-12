# One-file Windows setup

Use a clean x64 Windows checkout, PowerShell 7, the Windows Tauri prerequisites and Node 24. Run `npm ci` in `apps/desktop`, then `./installer/windows/build.ps1` at the repository root. The distributable is `installer/windows/dist/NodeDesk-Setup-x64.exe`. Only the build machine needs internet. The staging folder is intentionally ignored by git. Use a clean checkout to rebuild.

The packaging overlay embeds the WebView2 offline setup and the verified host and controller files. New installs default to controller only. The host MSI runs after the owner chooses hosting and accepts Windows elevation. Existing Sunshine installations are preserved and may require PIN approval in their own UI. Users can remove Sunshine separately via Windows Installed apps.

The preview workflow runs the desktop tests and an installation check in an ephemeral Windows machine. It publishes only on an explicitly marked preview commit. Check pairing on two physical PCs, verify live video and input, then disconnect, relaunch and reconnect before promoting a stable release.
