<p align="center">
  <img src="apps/desktop/src-tauri/icons/128x128.png" width="72" alt="NodeDesk logo" />
</p>

<h1 align="center">NodeDesk</h1>

<p align="center"><strong>Free, open-source remote desktop for Windows.</strong></p>

<p align="center">
  <a href="https://berkkarabacak.github.io/nodedesk/">Website and downloads</a> ·
  <a href="https://berkkarabacak.github.io/nodedesk/?help=1#setup">Send a friend the setup guide</a> ·
  <a href="#install">Install</a>
</p>

<p align="center">
  <a href="https://github.com/berkkarabacak/nodedesk/actions/workflows/ci.yml"><img src="https://github.com/berkkarabacak/nodedesk/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/berkkarabacak/nodedesk/releases/latest"><img src="https://img.shields.io/github/v/release/berkkarabacak/nodedesk" alt="Latest release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="License" /></a>
</p>

<p align="center">
  <a href="docs/architecture.md">Architecture</a> ·
  <a href="docs/security.md">Security</a> ·
  <a href="CONTRIBUTING.md">Contributing</a> ·
  <a href="#roadmap">Roadmap</a>
</p>

---

## What is NodeDesk?

Help a friend over the internet with a one-time code, or save your own computers on a private network. No NodeDesk account or subscription is required.

**Internet support** is part of the [Windows preview](https://github.com/berkkarabacak/nodedesk/tree/v1.4.0-preview.2). The default test relay is temporary. The stable release and main desktop source use a private LAN or VPN for saved computers.

## The dashboard

```text
MY COMPUTERS

🟢 AI Workstation
RTX 3090 • 64 GB RAM • Windows
CPU 14%   GPU 72%
[ CONNECT ]

🟢 Old Laptop
Intel i7 • 16 GB • Linux
CPU 8%
[ CONNECT ]

⚫ Bedroom PC
[ WAKE ]
```

## Install

### Windows x64 preview

[Download NodeDesk-Setup-x64.exe](https://github.com/berkkarabacak/nodedesk/releases/download/v1.4.0-preview.2/NodeDesk-Setup-x64.exe) · [Release notes and checksum](https://github.com/berkkarabacak/nodedesk/releases/tag/v1.4.0-preview.2) · [Source for this build](https://github.com/berkkarabacak/nodedesk/tree/v1.4.0-preview.2)

The unsigned preview is built from its own tag. It includes the host MSI, portable client and offline WebView2 setup. The stable v1.3.0 build on the releases page predates the Windows installer and pairing fixes.

#### Help a friend over the internet

1. Run the same setup on both PCs and choose **Internet support** on the first screen.
2. The person getting help selects **Create one-time code** and sends it privately. The helper enters the code and clicks **Connect**.
3. Compare the six digits over a separate call. If they match and you trust the helper, choose **Share view only** or **Allow remote control**. Select the screen and confirm.
4. Click **Stop sharing** to disconnect. **Ctrl+Shift+F11** revokes control. A new session requires a new invitation.

See [internet support and self-hosting](docs/internet-support.md) for limitations, test results and relay setup.

#### Save your own PCs on a private LAN or VPN

1. Run the same EXE on both PCs. On the helper's computer choose **Control my computers**. On the other PC choose **Allow this computer to be controlled** and approve the included Sunshine host installation.
2. On the helper's computer choose **Scan network**, then **Pair** next to the correct PC. Read the four-digit PIN to the owner.
3. The owner enters it under **Approve a pairing** and clicks **Approve**. If Sunshine already has its own login, approve in Sunshine. The helper closes the Moonlight confirmation, chooses **Done** and selects **Connect**.

Only approve trusted computers. Pairing persists after disconnect. You do not need to share the separate Settings access code for desktop control. It enables access to files, terminal commands and power controls. Revoke paired clients in Sunshine and remove any VPN share when finished. If you shared the Settings code, regenerate it. Removing NodeDesk leaves the Sunshine service installed. Remove it separately in Windows Installed apps if it is no longer needed.

### Linux and macOS

[Get the v1.3.0 packages](https://berkkarabacak.github.io/nodedesk/#downloads) for Linux x86-64 or Apple silicon. Controllers require Moonlight on these platforms. Linux hosts use Sunshine. The macOS build only controls other computers.

## How private network connections work

```text
                   NodeDesk app
                         │
             ┌───────────┴───────────┐
             │                       │
       Controller mode           Host mode
      (Moonlight technology)   (Sunshine technology)
             │                       │
             └──── Remote stream ────┘
```

NodeDesk wraps upstream Sunshine/Moonlight technology — managed, configured and
kept compatible — rather than re-implementing streaming. LAN discovery is automatic. NodeDesk also detects reachable [Tailscale](https://tailscale.com) peers. Details in
[docs/architecture.md](docs/architecture.md) and
[docs/networking.md](docs/networking.md).

## Security

- Authenticated pairing and certificate verification on every connection
- Encrypted streaming and clipboard channels (upstream Sunshine/Moonlight)
- NodeDesk's own agent channel - metrics, power, files, terminal - authenticates
  every request with an HMAC signature: the access code is never sent over the
  network, replays are rejected, and repeated failures lock the peer out
- File access from the network is confined to your own folders
- Access codes for this machine *and* every remote machine are stored in
  OS-provided secure storage, never in a config file
- Forget a computer to delete its code; regenerate yours to invalidate it
  everywhere, immediately
- Diagnostic exports redact all secrets
- Sunshine is **never** silently exposed to the public internet

The agent channel is authenticated and tamper-evident but **not encrypted** -
use Tailscale when the network itself is untrusted. The full model, including
what is *not* yet mitigated, is in [docs/security.md](docs/security.md). To
report a vulnerability, see [SECURITY.md](SECURITY.md).

## Account sync

Same-account computers can show up even when they are not on this LAN.
[ADR 0002](docs/adr/0002-account-based-fleet.md) is the decision: Google
sign-in, a device list, and connect only through a private or Tailscale
address the registry already has. There is no hole punching in this slice, and
Sunshine is still not opened to the public internet. With nobody signed in,
discovery behaves exactly as before.

This repository does not contain a Google Cloud project or a hosted registry.
The owner supplies both:

1. **Google OAuth Desktop client id** — public PKCE client, no client secret.
   Set `NODEDESK_GOOGLE_CLIENT_ID`, or Settings → Advanced → Sign-in client ID.
   Loopback redirect: `http://127.0.0.1:<port>/callback`.
2. **Registry base URL** — HTTPS service that implements the contract in
   `apps/desktop/src-tauri/src/registry.rs`. Set `NODEDESK_REGISTRY_URL`, or
   Settings → Advanced → Account service address. `mock://local` is an
   in-process stub for development, not a fleet.

## Roadmap

Priorities, in order: **stability → security → simplicity → performance →
features.**

**v1.0 (Windows) ships:** one installer · host + controller in one app ·
automatic Sunshine install & configuration · Moonlight-based desktop connect ·
LAN discovery · PIN pairing without the web UI · Tailscale detection ·
computer dashboard with live CPU/RAM/GPU · clipboard sync ·
wake/sleep/restart/shutdown/lock · diagnostics · update checks.

**v1.1 added:** drag & drop file transfer with automatic resume · integrated
remote terminal · AI service discovery.

**v1.2 adds:** Linux host packages (AppImage/deb, automatic Sunshine
bootstrap on Debian/Ubuntu) · macOS controller (dmg) · headless virtual
display support on Windows (consent-gated driver install).

**Next:** beta/nightly update channels · hardware compatibility matrix ·
in-place auto-updates.

The defining test of NodeDesk:

> Can a non-technical person install this on two computers and remotely control
> one from the other without knowing what Sunshine, Moonlight, codecs, ports,
> VPNs or streaming protocols are?

If the answer is no, we keep simplifying.

## Repository layout

All implementation currently lives under `apps/desktop/`:

```text
apps/desktop/src/            React UI (dashboard, device detail, settings)
apps/desktop/src-tauri/src/  Rust core:
  agent.rs                     host agent HTTP service (authenticated)
  auth.rs                      request signing, replay + brute-force defence
  client.rs                    signed client for talking to another host
  safepath.rs                  path confinement for network file requests
  files.rs                     resumable file transfer
  terminal.rs                  remote command execution
  discovery.rs                 LAN broadcast + tailnet discovery
  account.rs                   Google sign-in session (OS secure storage)
  registry.rs                  account device list; merges into the dashboard
  monitor.rs                   CPU/RAM/GPU/VRAM metrics, AI service detection
  sunshine.rs / moonlight.rs   upstream host and client integration
  headless.rs                  virtual display driver management
  release.rs                   upstream download origin checks
  state.rs                     settings file + OS secure storage
installer/                   Per-platform packaging notes
website/                     Project website (GitHub Pages)
docs/                        Architecture, security, networking, upstream, development
docs/adr/                    Architecture decision records
```

The top-level `agent/`, `streaming/`, `networking/`, `discovery/`,
`monitoring/` and `file-transfer/` directories hold **design notes** for those
subsystems, not code. They document intent and open questions; the working
implementation is the Rust modules listed above.

## Development

See [docs/development.md](docs/development.md). Quick start:

```bash
cd apps/desktop
npm install
npm run dev        # UI in a browser (mock backend)
npm run tauri dev  # full desktop shell (requires Rust)
```

Every change is checked by CI: Rust unit tests and clippy (warnings are errors)
on Windows, Linux and macOS, a **simulated two-machine end-to-end test** (a real
agent over real TCP plays the other computer - discovery, signed requests,
replay rejection, pairing approval, resumable file transfer, terminal), frontend
unit and component tests, and a dependency audit. Installer bundles for all
three platforms are built on tagged releases.

## Contributing

NodeDesk is a community open-source project. Read
[CONTRIBUTING.md](CONTRIBUTING.md), grab a
[`good first issue`](https://github.com/berkkarabacak/nodedesk/labels/good%20first%20issue),
and join the
[Discussions](https://github.com/berkkarabacak/nodedesk/discussions).

## License

GPL-3.0-only — see [LICENSE](LICENSE). NodeDesk is built on Sunshine (GPL-3.0)
and Moonlight (GPL-3.0); attribution and redistribution requirements are
documented in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). NodeDesk is
not affiliated with or endorsed by LizardByte or the Moonlight project.
