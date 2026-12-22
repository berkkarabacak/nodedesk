<p align="center">
  <img src="apps/desktop/src-tauri/icons/128x128.png" width="72" alt="NodeDesk logo" />
</p>

<h1 align="center">NodeDesk</h1>

<p align="center">Free, open-source remote desktop for your computers and one-time help for friends.</p>

<p align="center">
  <a href="https://berkkarabacak.github.io/nodedesk/">Website</a> ·
  <a href="https://berkkarabacak.github.io/nodedesk/#setup">Setup guide</a> ·
  <a href="https://berkkarabacak.github.io/nodedesk/?help=1#setup">Send a friend the guide</a> ·
  <a href="docs/README.md">Documentation</a>
</p>

[![CI](https://github.com/berkkarabacak/nodedesk/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/berkkarabacak/nodedesk/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-GPL--3.0-blue)](LICENSE)

## Download

**[Download NodeDesk for Windows x64](https://github.com/berkkarabacak/nodedesk/releases/download/v1.6.0-preview.1/NodeDesk-Setup-x64.exe)** · 369 MB · 1.6.0-preview.1 · unsigned

Use the same EXE on both PCs. Windows may show an unknown publisher warning. Check the [release notes](https://github.com/berkkarabacak/nodedesk/releases/tag/v1.6.0-preview.1), [SHA-256 checksum](https://github.com/berkkarabacak/nodedesk/releases/download/v1.6.0-preview.1/SHA256SUMS.txt) and [exact source](https://github.com/berkkarabacak/nodedesk/tree/v1.6.0-preview.1).

[Linux x64 and Apple silicon downloads](https://berkkarabacak.github.io/nodedesk/#downloads) are the older 1.3.0 release. They use the private network workflow. The new personal and one-time support screens are available in the Windows preview.

## Reach your own laptop

1. Install NodeDesk on both Windows PCs. Choose **Install Tailscale & sign in** and use the same personal account on both. NodeDesk downloads the network component with your approval if needed.
2. On the laptop you want to control, choose **Allow access → Enable hosting** and approve Windows setup.
3. On the other PC, select **Pair**. Enter the four digits on the laptop, choose **Approve pairing** and close the Moonlight confirmation.
4. Select **Connect**. On future visits, open **My computers** and choose **Connect** again.

Keep the laptop awake and online with an active display. Before travelling, [check the lid and restart behavior on your own hardware](docs/testing.md). This mode uses [Tailscale](https://tailscale.com/terms) for sign-in and private networking. You can use **Advanced LAN** without an account on a trusted network.

**Removing access** — Select **Revoke all pairings on this PC** on the host. This also removes LAN pairings. If you already managed Sunshine yourself, revoke the clients in its dashboard. Closing NodeDesk or signing out of Tailscale leaves Sunshine pairings intact. Sunshine and Tailscale are uninstalled separately.

## Share text or your microphone

Use the Windows 1.6 preview on both PCs. Both features start off and work only with **My computers**.

1. Connect to your saved PC. Switch back to NodeDesk on your local PC. Select **Sync text both ways**, **Send my microphone** or both, then **Start sharing**.
2. In NodeDesk on the remote desktop, choose your local PC and **Review request**. Compare the six digits on both screens. If they match, check the box and choose **Allow**.
3. Use **Stop sharing** on either PC when you finish. Disconnecting also stops sharing. Requests expire in two minutes and sessions last up to four hours.

**Clipboard** syncs newly copied plain text up to 60 KiB in either direction. Files and images stay local. Text you copy can include passwords. Stop sharing before copying anything private.

**Microphone** sends your local default mic to apps on the remote PC. On that remote PC only, install the standard [VB-CABLE driver](https://vb-audio.com/Cable/) once and restart Windows. Leave device names unchanged. Select **CABLE Output** as the microphone in the remote call app. Keep your normal speakers selected. VB-CABLE is a separate download with its own [license](https://vb-audio.com/Services/licensing.htm). Clipboard sync works without it.

See the [two-PC test guide](docs/testing.md#clipboard-and-microphone-checks) before relying on a remote call.

## Help a friend

Choose **Internet support** on both PCs. Your friend creates a one-time code and shares it privately. Enter it, compare the six digits on a separate call, then let your friend choose what to share. **Stop sharing** ends the session. **Ctrl + Shift + F11** revokes control.

Each new session needs approval. The default test relay is temporary and can go offline. [Run your own relay](deploy/relay/README.md) or read the [one-time support guide](docs/internet-support.md). This mode works without Tailscale sign-in on either PC.

## Repository

| Path | Purpose |
| --- | --- |
| [apps/desktop](apps/desktop/) | React interface, Rust and Tauri application, tests |
| [installer/windows](installer/windows/) | One-file Windows installer and packaging instructions |
| [services/relay](services/relay/) | Python relay and protocol tests for one-time support |
| [deploy/relay](deploy/relay/) | Optional Linux service setup and operations |
| [website](website/) | Public setup guide and downloads on GitHub Pages |
| [docs](docs/README.md) | Architecture, security, development, tests and releases |
| [.github/workflows](.github/workflows/) | Builds, integration checks, deployment and packaging |

`main` contains the current source, site and tests. Release tags pin the source for published downloads. Use the [development guide](docs/development.md) to build locally and the [testing guide](docs/testing.md) to see what the preview covers.

## Contributing and security

Read [CONTRIBUTING.md](CONTRIBUTING.md) and the [code of conduct](CODE_OF_CONDUCT.md). [Report bugs](https://github.com/berkkarabacak/nodedesk/issues/new/choose) without including private identifiers, PINs or access codes. Follow [SECURITY.md](SECURITY.md) for private vulnerability reports.

The optional Advanced LAN agent can access files, commands and power controls. Its authenticated traffic lacks transport encryption. Keep it on a trusted private network and protect the separate agent code. See the [security model](docs/security.md).

## License

NodeDesk is licensed under [GPL-3.0-only](LICENSE). It uses [Sunshine](https://github.com/SunshineStream/Sunshine) and [Moonlight](https://moonlight-stream.org/). See [third-party notices](THIRD_PARTY_NOTICES.md) and [upstream sources](installer/windows/SOURCES.txt).
