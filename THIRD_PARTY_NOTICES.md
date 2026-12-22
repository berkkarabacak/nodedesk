# Third-Party Notices

NodeDesk is built on and distributes open-source software. This file is the
canonical attribution list; it is regenerated and verified before each
release.

## Streaming stack

### Sunshine

- <https://github.com/LizardByte/Sunshine>
- License: **GPL-3.0** — © LizardByte and contributors
- Use in NodeDesk: managed host component (unmodified upstream build),
  deployed and configured by the NodeDesk installer.

### Moonlight

- <https://github.com/moonlight-stream>
- License: **GPL-3.0** — © Moonlight project contributors
- Use in NodeDesk: client protocol technology for remote desktop sessions.

NodeDesk is not affiliated with or endorsed by LizardByte or the Moonlight
project. “Sunshine” and “Moonlight” are referenced descriptively.

## Application framework

### Tauri

- <https://tauri.app> — License: Apache-2.0 / MIT

### React

- <https://react.dev> — License: MIT

### Tailwind CSS

- <https://tailwindcss.com> — License: MIT

### lucide-react (icons)

- <https://lucide.dev> — License: ISC

### snow

- <https://github.com/mcginty/snow> — Apache-2.0 or MIT. NodeDesk uses this
  Rust implementation of the Noise Protocol Framework to encrypt clipboard
  and microphone sharing in **My computers**.

## Inherited via upstream builds

Sunshine/Moonlight builds bundle components under their own licenses
(including but not limited to ffmpeg (LGPL/GPL), Opus (BSD), and
vendor encoder SDKs such as NVENC/AMF/Quick Sync wrappers). Refer to the
upstream projects' own THIRD-PARTY notices for the authoritative list.

## Optional integrations

### Tailscale

- <https://tailscale.com> — Tailscale client is **not** distributed with
  NodeDesk. With explicit approval, NodeDesk can download the Windows MSI
  directly from pkgs.tailscale.com and verify its pinned SHA-256. It uses
  the installed Tailscale CLI for authentication and device discovery. Tailscale's own terms and licenses apply to its software.

### VB-Audio VB-CABLE

- <https://vb-audio.com/Cable/> — The standard VB-CABLE Windows driver is an
  optional third-party component for receiving microphone audio on the host.
  NodeDesk links to VB-Audio for separate installation. The driver is not
  bundled. Check [VB-Audio’s licensing terms](https://vb-audio.com/Services/licensing.htm), particularly for professional use.

---

*This list must be reviewed per [docs/upstream.md](docs/upstream.md) before
every tagged release.*
