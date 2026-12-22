# NodeDesk engineering handover

**22 December 2026 · Windows x64 · 1.8.0-preview.1**

Start from [main](https://github.com/berkkarabacak/nodedesk/tree/main). The latest Windows preview is public. **The highest priority is to prove that a saved laptop can be reached from another network, with the lid closed, and reconnected after a restart.** Those outcomes still need physical testing.

[Windows release](https://github.com/berkkarabacak/nodedesk/releases/tag/v1.8.0-preview.1) · [Setup website](https://berkkarabacak.github.io/nodedesk/#setup) · [Voice guide](https://berkkarabacak.github.io/nodedesk/?mode=voice#setup) · [Test record](testing.md) · [Security model](security.md)

[First assignment](#first-assignment-for-the-next-agent) · [Hardware checklist](#physical-acceptance-checks) · [Code map](#where-to-work) · [Build](#reproduce-the-build) · [Open work](#operational-work-and-next-decisions)

## Product goal

NodeDesk is a free, GPL-3.0-only remote desktop app. The target experience is one Windows installer, one initial sign-in and approval, then one or two clicks to reach a saved computer. People should be able to share the same download with friends. Keep setup decisions inside the app, make access visible and revocable, and avoid repeated passwords where the platform supports established trust. Respect Windows sign-in, device policies and consent prompts.

The other priority is hands-free use. A person using a headset should be able to hear their options and control the laptop by speaking. The preview has fixed English commands. Open-ended screen understanding and autonomous multi-step tasks remain future work.

## First assignment for the next agent

> Reproduce the released Windows experience before changing it. Run the two-PC checks below on authorized test machines. Record the first point where a user has to troubleshoot, install another component or repeat a pairing. Fix the highest-impact reproducible problem in a focused change, add a regression test and update the test record. If hardware is unavailable, exercise the Windows CI and synthetic paths and mark the physical checks as pending. Report the commit, evidence, remaining limitations and any operator action needed.

Keep the [current release source](https://github.com/berkkarabacak/nodedesk/tree/fb77ccd271ece308baf6052c09d9da09d8207a7c) separate from the [main snapshot reviewed for this guide](https://github.com/berkkarabacak/nodedesk/tree/c86861aaede33b6c7862a9fe654b83445bf2a555). The latter includes the updated website, test record and checksum pin. Fetch current main before starting any work.

## What users can do today

| Path | How it works | Important limit |
| --- | --- | --- |
| **My computers** | Install NodeDesk on both PCs. Use the same personal Tailscale account. Enable Sunshine hosting, approve a four-digit pairing once and reconnect from the saved list with Moonlight. | NodeDesk can download Tailscale after approval. Sunshine is a separate opt-in service. Online means network presence. Verify a live desktop and working input before calling a session connected. |
| **Windows Remote Desktop** | NodeDesk on the controller launches the built-in Windows client for a reachable private address. Microphone and clipboard redirection are independent options. | The host needs RDP enabled and a supported Windows edition. Windows Home can be the client. Windows controls credentials, policy and the physical screen lock. |
| **Internet support** | Two people use a single-use invitation, compare six digits independently and approve view or control. The invitation expires after five minutes. Sessions last up to an hour. | An awake, signed-in host with a working display is required. No unattended login or audio. A new session requires fresh approval. **Ctrl+Shift+F11** revokes control. |
| **Advanced LAN** | Private-network discovery, pairing and optional device management. | The optional agent’s file and terminal traffic lacks transport encryption. Keep it on trusted networks. Do not expose RDP, Sunshine or the LAN agent publicly. |
| **Voice control** | On the Windows desktop to control, open NodeDesk and press **Ctrl+Alt+F9**. Wait for the greeting, say “Computer list windows”, then “Computer switch one”. Say “Stop listening” to release the microphone. | The bundled Vosk model works offline. Commands act in the current Windows session. Over RDP, enable mic redirection and start NodeDesk **inside the remote session**. No separate speech app or API key is needed. |

**Microphone and clipboard are separate from voice commands.** RDP is the simplest path for calling apps and copy/paste without an extra audio driver. Moonlight streaming has a separate approval flow for newly copied plain text up to 60 KiB in both directions. Its controller-to-host microphone path currently needs a compatible VB-CABLE endpoint on the host. A single NodeDesk download has not eliminated all external dependencies in every mode.

**Revocation matters.** A saved list entry is a convenience. Sunshine trusts paired certificates independently. Signing out of Tailscale or uninstalling NodeDesk does not revoke them. The host’s **Revoke all pairings** action affects every Sunshine client, including LAN clients. Use a disposable host for that test.

## What has been verified

| Evidence | Result for the 1.8 preview |
| --- | --- |
| [Desktop checks](https://github.com/berkkarabacak/nodedesk/actions/runs/51130980408) and [Windows integration](https://github.com/berkkarabacak/nodedesk/actions/runs/51130980296) | 44 interface tests, 91 Windows Rust tests and six separate integration checks passed. The service tests used a disposable Windows VM. |
| [Installer](https://github.com/berkkarabacak/nodedesk/actions/runs/51130980352) and [public download](https://github.com/berkkarabacak/nodedesk/actions/runs/51133970605) | Clean install, launch, installed voice self-test and host opt-in check passed. The public EXE matched its checksum. Website checks covered 390 and 1366 pixel widths. |
| [Voice vocabulary](https://github.com/berkkarabacak/nodedesk/actions/runs/51132169767) and [continuous session](https://github.com/berkkarabacak/nodedesk/actions/runs/51132828040) | One synthetic voice matched all 35 phrases individually. A simulated headset exercised pause, resume, note cancellation, confirmed navigation and spoken stop. Playback was redirected to a null device. |
| [Main CI before handover](https://github.com/berkkarabacak/nodedesk/actions/runs/51133970559) | Windows, Linux, frontend, website and dependency audit passed. The macOS job was cancelled. No new macOS or Linux release is claimed. |

The full voice simulation used a [temporary Windows fixture](https://github.com/berkkarabacak/nodedesk/blob/1b93b8051a90cd038bde960954c7a812a67756fa/installer/Headset.cs). The installed helper self-test remains part of packaging. Restore a repeatable fixture in the test suite if changing speech timing. The assistant ignores audio during its own replies. A test that speaks too early can lose its first command.

## Physical acceptance checks

Use two Windows x64 PCs under your control, a headset and a second network such as a phone hotspot. Keep local recovery access during setup. Use harmless text and blank documents. Follow the [detailed checklist](testing.md).

1. **Personal access.** Start clean. Record every approval and extra installation. Pair once, move the controller to the second network, verify moving video, mouse and typing, disconnect, reopen and reconnect without a second PIN.
2. **Lid and reboot.** Use AC power and the Windows plugged-in lid action **Do nothing**. Check lid close, reopen, sign-out and reboot separately. Record the display and power state when a failure occurs. Idle-sleep prevention requires the app to stay running. The monitor can reactivate an installed compatible virtual display. Some hardware still needs a driver.
3. **Remote audio and text.** Test RDP with neither permission, each alone, then both. Check a real remote recording meter and clipboard in both directions. Deny a resource and verify the denial is honored. Test Moonlight separately.
4. **Hands-free operation.** Try a real headset locally and through RDP. Test window switching, selection read-back, note save and cancel, and a navigation choice that expires after ten seconds. Confirm pause leaves the mic on for resume. Check spoken stop, the shortcut during playback, session lock and disconnect.
5. **Friend support.** Verify view-only first, explicit control consent, emergency revocation, rejection of a reused code and disconnect on network loss. An independent review of the support protocol remains outstanding.

Record each result in [testing.md](testing.md) with date, build, Windows edition, GPU/display, network type, steps, expected and actual behavior, and pass, fail or blocked. Omit private addresses, names, credentials, codes, transcripts and personal screen contents.

## Where to work

Paths below are relative to the repository root. Read the [architecture guide](architecture.md) and [contribution rules](../CONTRIBUTING.md) before substantial changes.

| Area | Entry points |
| --- | --- |
| Desktop UI and native commands | [App.tsx](../apps/desktop/src/App.tsx), [Personal.tsx](../apps/desktop/src/Personal.tsx), [main.rs](../apps/desktop/src-tauri/src/main.rs) |
| Account peers, streaming and display | [personal.rs](../apps/desktop/src-tauri/src/personal.rs), [sunshine.rs](../apps/desktop/src-tauri/src/sunshine.rs), [moonlight.rs](../apps/desktop/src-tauri/src/moonlight.rs), [headless.rs](../apps/desktop/src-tauri/src/headless.rs) |
| RDP and stream sharing | [RemoteDesktop.tsx](../apps/desktop/src/RemoteDesktop.tsx), [rdp.rs](../apps/desktop/src-tauri/src/rdp.rs), [Sharing.tsx](../apps/desktop/src/Sharing.tsx), [sharing/](../apps/desktop/src-tauri/src/sharing/) |
| Speech | [Voice.tsx](../apps/desktop/src/Voice.tsx), [voice.rs](../apps/desktop/src-tauri/src/voice.rs), [Engine.cs](../apps/desktop/voice/Engine.cs) for recognition, [Voice.cs](../apps/desktop/voice/Voice.cs) for interaction, [Desktop.cs](../apps/desktop/voice/Desktop.cs) for Windows actions |
| Assisted support | [support/](../apps/desktop/src/support/), [assistance.rs](../apps/desktop/src-tauri/src/assistance.rs), [Python relay](../services/relay/README.md), [server setup](../deploy/relay/README.md) |
| Distribution | [Windows packaging](../installer/windows/README.md), [download page](../website/src/pages/Home.tsx), [workflows](../.github/workflows/), [release checklist](releases.md) |

## Reproduce the build

Use Windows x64, PowerShell 7, Node.js 24, stable Rust with Clippy, Microsoft C++ build tools, Windows SDK, WebView2 and the Windows .NET Framework compiler. These are developer prerequisites. Run from a clean checkout. See [development.md](development.md) for other platforms.

```powershell
git clone https://github.com/berkkarabacak/nodedesk.git
Set-Location nodedesk
git switch main
git rev-parse HEAD

Push-Location apps/desktop
npm ci
npm test
npm run build
Push-Location src-tauri
cargo check --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
Pop-Location
Pop-Location

Push-Location website
npm ci
npm run build
Pop-Location
```

For native development, use `npm run tauri dev` in `apps/desktop`. The browser preview uses simulated LAN data. A bare Tauri build omits the packaged payload. For a full installer, run the following from the repository root after the checks above.

```powershell
./installer/windows/build.ps1
Get-FileHash ./installer/windows/dist/NodeDesk-Setup-x64.exe -Algorithm SHA256
```

The build stages pinned binaries and the English speech model. Its staging directory must be absent on the next build. Use a fresh checkout. Run service-installing smoke tests on disposable Windows CI runners. The [relay tests](../services/relay/README.md) run separately on loopback.

## Operational work and next decisions

### Move support to a permanent relay

At handover, the [public directory](https://berkkarabacak.github.io/nodedesk/relay.json) pointed to a temporary Quick Tunnel. The [candidate](../deploy/relay/candidate.json) is empty. A permanent Ubuntu or Debian deployment using a Tailscale-provided hostname was proposed. No working server login or completed cutover is established by this repository. If the connector is not signed in, the server operator must complete the private sign-in. Keep credentials, sign-in links and server details out of Git. Follow the [deployment guide](../deploy/relay/README.md), verify the public health endpoint, test the candidate on `preview/windows-setup` with the [support workflow](../.github/workflows/support-check.yml), then switch the [public directory file](../website/public/relay.json) and recheck. Keep the old route available for rollback. This relay serves attended support only.

### Check existing branches before reusing code

These pull requests were open at handover. Review their diffs against the current tree. An older branch may overlap with fixes already on main.

| Pull request | How to use it |
| --- | --- |
| [11 · UI and account redesign](https://github.com/berkkarabacak/nodedesk/pull/11) | Separate design and Google sign-in work on `ui-redesign`. Google OAuth and the proposed hosted device directory are outside the shipped preview. |
| [13 · Session grants](https://github.com/berkkarabacak/nodedesk/pull/13) | Draft against `ui-redesign`. Read [issue 6](https://github.com/berkkarabacak/nodedesk/issues/6), [issue 8](https://github.com/berkkarabacak/nodedesk/issues/8) and [issue 9](https://github.com/berkkarabacak/nodedesk/issues/9) in that context. Do not assume these access controls exist on main. |
| [2 · Startup](https://github.com/berkkarabacak/nodedesk/pull/2) and [3 · Fleet](https://github.com/berkkarabacak/nodedesk/pull/3) | Historical drafts about Windows startup and account discovery. Reproduce relevant behavior on the current release first. |
| [4 · Earlier handover](https://github.com/berkkarabacak/nodedesk/pull/4) | September project snapshot. It predates the current release. |

### Product decisions still open

- **Voice scope.** Preserve opt-in listening, visible stop controls, local processing, a fixed action list and confirmation. Anyone in earshot can speak commands. Notes remain drafts until explicitly saved to Documents, which may sync. Review privacy, permissions, failure handling and cost before adding screen capture or cloud inference. Keep arbitrary command execution outside the voice interface.
- **Release readiness.** The Windows installer is unsigned. Physical acceptance, a durable relay, signing and security review are outstanding. Maintain separate evidence for each. The current [update checker](../apps/desktop/src-tauri/src/update.rs) queries GitHub’s latest stable release, which points to 1.3.0. Use the pinned preview for testing.

## Publish a future preview

Follow [releases.md](releases.md). Give the next preview a fresh version across the npm, Tauri and Cargo files. Check the Windows setup and integration workflows on `preview/windows-setup`. Publish a reviewed build through the Windows setup preview workflow on main. Verify its installer and checksum before changing the website, README and [download verification pins](../.github/workflows/check-download.yml). Confirm Pages and the public download check pass. Keep the previous release available for rollback.

**Current reference download** · [NodeDesk-Setup-x64.exe](https://github.com/berkkarabacak/nodedesk/releases/download/v1.8.0-preview.1/NodeDesk-Setup-x64.exe) · 424,285,490 bytes · [SHA256SUMS.txt](https://github.com/berkkarabacak/nodedesk/releases/download/v1.8.0-preview.1/SHA256SUMS.txt)

```text
b9dd576a57e442db2ff1b56f48ffd09417a1d11cafd124beb8a376d3886ad791
```
