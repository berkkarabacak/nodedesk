# One-file Windows setup

[Download the Windows x64 preview](https://github.com/berkkarabacak/nodedesk/releases/tag/v1.6.0-preview.1) or follow these instructions to build it.

## Build from a clean checkout

Use Windows x64, PowerShell 7, Node.js 24 and the [desktop build prerequisites](../../docs/development.md). Run from the repository root.

```powershell
Push-Location apps/desktop
npm ci
Pop-Location
./installer/windows/build.ps1
```

[build.ps1](build.ps1) downloads and checks the pinned Sunshine installer and portable Moonlight archive, stages the licenses and source references, and builds an NSIS installer with the WebView2 offline runtime. The output is `installer/windows/dist/NodeDesk-Setup-x64.exe`. The output directory also contains `SHA256SUMS.txt`, `VERSION.txt` and `RELEASE.md`. Build again from a clean checkout to avoid stale payloads.

A bare Tauri build omits the packaged host and controller. Use the script for distribution. The `-SmokeTest` switch installs software and is restricted to disposable GitHub-hosted Windows runners.

## First use

Personal sign-in requires internet access. With approval, NodeDesk downloads the Tailscale MSI from the vendor, verifies its checksum and opens the account page. The Sunshine service is installed only after the user enables hosting. Windows may ask for administrator approval. Existing Sunshine installations can require PIN approval in their own dashboard.

For [session sharing](../../README.md#share-text-or-your-microphone), run this preview on both PCs. Clipboard text needs no driver. To receive a microphone, install [VB-CABLE](https://vb-audio.com/Cable/) separately on the remote PC and restart Windows. The installer does not change Windows audio defaults.

Remove trusted clients on the host before retiring a PC. Removing NodeDesk leaves Sunshine and Tailscale installed. Uninstall them separately in Windows if no longer needed.

See the [source manifest](SOURCES.txt), [preview release notes](RELEASE.md) and [release checklist](../../docs/releases.md).
