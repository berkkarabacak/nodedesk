# One-file Windows setup

[Download the Windows x64 preview](https://github.com/berkkarabacak/nodedesk/releases/tag/v1.8.0-preview.1) or follow these instructions to build it.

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

[voice.ps1](voice.ps1) stages the hash-verified Vosk runtime and English model, then compiles the helper with the Windows .NET Framework compiler. No Python or model download is required at runtime. To test just the helper on a Windows build machine with a desktop speech voice, use a new output directory.

```powershell
./installer/windows/voice.ps1 -Destination "$env:TEMP/NodeDeskVoiceTest" -SelfTest
```

## First use

For [offline voice control](../../docs/voice.md), open **My computers** and press **Ctrl+Alt+F9**. No streaming setup or sign-in is required.

Choose [Windows Remote Desktop](../../README.md#use-windows-remote-desktop) for built-in microphone and clipboard sharing. This uses the local Windows RDP client. The remote PC needs Remote Desktop enabled and private network reachability. Neither PC needs a separate driver or network component for direct connections.

For My computers streaming, personal sign-in requires internet access. With approval, NodeDesk downloads the Tailscale MSI from the vendor, verifies its checksum and opens the account page. The Sunshine service is installed only after the user enables hosting. Windows may ask for administrator approval. Existing Sunshine installations can require PIN approval in their own dashboard.

Remove trusted clients on the host before retiring a PC. Removing NodeDesk leaves Sunshine and Tailscale installed. Uninstall them separately in Windows if no longer needed.

See the [source manifest](SOURCES.txt), [preview release notes](RELEASE.md) and [release checklist](../../docs/releases.md).
