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

NodeDesk is a free, open-source TeamViewer alternative for Windows. Sign in through Tailscale to reach your own computers across networks. Choose Internet support to help someone with a one-time code instead.

The [Windows preview source](https://github.com/berkkarabacak/nodedesk/tree/v1.5.0-preview.1) includes My computers and Internet support. The main desktop source and stable 1.3.0 packages use the older LAN or VPN workflow. The temporary support relay is separate from personal connections.

## Install

### Windows x64 preview

[Download NodeDesk-Setup-x64.exe](https://github.com/berkkarabacak/nodedesk/releases/download/v1.5.0-preview.1/NodeDesk-Setup-x64.exe) · [Release notes and checksum](https://github.com/berkkarabacak/nodedesk/releases/tag/v1.5.0-preview.1) · [Source for this build](https://github.com/berkkarabacak/nodedesk/tree/v1.5.0-preview.1)

The unsigned preview is built from its own tag. It includes the host MSI, portable client and offline WebView2 setup. The stable v1.3.0 build on the releases page predates the Windows installer and pairing fixes.

#### My computers

1. Open NodeDesk and choose **Install Tailscale & sign in**. Approve Windows setup and sign in through your browser. Use the same personal Tailscale account on both PCs. NodeDesk uses the official vendor download for this optional component and verifies its checksum. Internet access is required. [Tailscale terms](https://tailscale.com/terms) apply.
2. On the computer you want to control, choose **Allow access → Enable hosting** and approve Sunshine setup. This service remains installed and paired clients can reconnect even if you close NodeDesk.
3. On your other computer select **Pair**. Enter the four digits on the host and press **Approve pairing**. Close the Moonlight result dialog, then choose **Connect**. Next time just choose **Connect**.
4. Keep the host powered, online and awake with an active display. For a closed lid, configure Windows lid power options and check the laptop settings in NodeDesk. Some machines require a virtual display driver. Test before leaving home.

Your list shows Windows devices on your Tailscale account, including PCs still needing host setup. A saved entry remembers a successful pairing. It cannot override host revocation. Use **Revoke all pairings on this PC** to remove all Sunshine clients including LAN clients. With an existing Sunshine account, use its local dashboard. Signing out of Tailscale or removing NodeDesk does not revoke Sunshine certificates. Uninstall Sunshine and Tailscale separately in Windows if no longer needed.

**What has been tested.** The [Windows integration test](https://github.com/berkkarabacak/nodedesk/actions/runs/50944436506) loaded the real Tailscale sign-in prompt without authenticating a user. On a disposable Windows runner, it paired Sunshine with Moonlight, started a desktop session, disconnected, reconnected and verified revocation. Both sessions received video packets on loopback. The test machine had no audio device. [Test source](https://github.com/berkkarabacak/nodedesk/commit/3d6ba7a1ea99fefac98dcb7165f3d4300bebc86d).

**What still needs a physical test.** Sign in on two PCs on different networks, pair them, then check live video and input. Repeat after a reboot and with the laptop lid closed. Verify that revoking all host pairings blocks the old controller before trusting the installation for travel.

#### Help a friend over the internet

1. Run the same setup on both PCs and choose **Internet support** on the first screen.
2. The person getting help selects **Create one-time code** and sends it privately. The helper enters the code and clicks **Connect**.
3. Compare the six digits over a separate call. If they match and you trust the helper, choose **Share view only** or **Allow remote control**. Select the screen and confirm.
4. Click **Stop sharing** to disconnect. **Ctrl+Shift+F11** revokes control. A new session requires a new invitation.

See [internet support and self-hosting](docs/internet-support.md) for limitations, test results and relay setup.

#### Save your own PCs on a private LAN or VPN

1. Run the same EXE on both PCs and choose **Advanced LAN**. On the helper's computer choose **Control my computers**. On the other PC choose **Allow this computer to be controlled** and approve the included Sunshine host installation.
2. On the helper's computer choose **Scan network**, then **Pair** next to the correct PC. Read the four-digit PIN to the owner.
3. The owner enters it under **Approve a pairing** and clicks **Approve**. If Sunshine already has its own login, approve in Sunshine. The helper closes the Moonlight confirmation, chooses **Done** and selects **Connect**.

Only approve trusted computers. Pairing persists after disconnect. You do not need to share the separate Settings access code for desktop control. It enables access to files, terminal commands and power controls. Revoke paired clients in Sunshine and remove any VPN share when finished. If you shared the Settings code, regenerate it. Removing NodeDesk leaves the Sunshine service installed. Remove it separately in Windows Installed apps if it is no longer needed.

### Linux and macOS

[Get the v1.3.0 packages](https://berkkarabacak.github.io/nodedesk/#downloads) for Linux x86-64 or Apple silicon. Controllers require Moonlight on these platforms. Linux hosts use Sunshine. The macOS build only controls other computers.

## How Advanced LAN connections work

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

The defining test for NodeDesk remains simple.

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
