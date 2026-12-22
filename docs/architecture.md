# Architecture

The [desktop app](../apps/desktop/) combines a React and TypeScript interface with a Rust core in Tauri 2. [App.tsx](../apps/desktop/src/App.tsx) selects the initial screen. A Windows installation opens the personal screen with Windows Remote Desktop and My computers. The browser development build uses a mock backend for the LAN interface.

## Voice control in a Windows session

[Voice.tsx](../apps/desktop/src/Voice.tsx) requests start, stop and status. The [Rust worker](../apps/desktop/src-tauri/src/voice.rs) holds the global stop shortcut and captures 16 kHz mono PCM16 with WinMM. It pipes 20 ms frames to a per-session [Windows helper](../apps/desktop/voice/) in the installed payload. Only fixed phase names come back. The helper uses the bundled Vosk grammar, an independent dictation recognizer, Windows speech synthesis and UI Automation. Recognition is gated during spoken feedback. Confirmed notes go to Documents. The helper exits when its input pipe closes.

This feature runs in the current interactive Windows session. With native RDP redirection, the remote instance receives headset audio as a Windows recording device. There is no new remote command endpoint.

## Four connection paths

| Mode | Sign-in and discovery | Approval | Session |
| --- | --- | --- | --- |
| Windows Remote Desktop | Direct name, private IPv4 or selected account device | Windows checks the login and resource requests | The Windows Remote Desktop client owns the session |
| My computers | Tailscale lists eligible Windows peers on the same personal account | The host approves a four-digit PIN once per pairing | Moonlight connects to Sunshine over the private network |
| Internet support | An invitation joins two clients through a relay | Both compare a verification number, then the host grants one session | Screen sharing runs in the web view with optional Windows input |
| Advanced LAN | UDP discovery, saved hosts and manual addresses | Desktop pairing and optional agent authorization are separate | Sunshine and Moonlight handle video. The optional agent handles management actions. |

### Windows Remote Desktop

[RemoteDesktop.tsx](../apps/desktop/src/RemoteDesktop.tsx) submits a direct address or a Tailscale device ID and two explicit resource choices to [rdp.rs](../apps/desktop/src-tauri/src/rdp.rs). Direct names resolve to a private IPv4 address before writing the temporary profile. The other route refreshes the same-account device list. Both launch the Windows system client with a generated profile containing the resolved IP, never a password. Windows handles sign-in, redirection and disconnection. This path does not install components, start a host service or depend on a Moonlight pairing.

### My computers

[Personal.tsx](../apps/desktop/src/Personal.tsx) calls [personal.rs](../apps/desktop/src-tauri/src/personal.rs) with a device ID. The Rust side refreshes the account and finds the eligible online peer before a connection. NodeDesk remembers a successful pairing using both device IDs and the remote private address. The host checks a single pending request against eligible peers when NodeDesk manages PIN approval.

[Sunshine](../apps/desktop/src-tauri/src/sunshine.rs) runs as a separate Windows service. [Moonlight](../apps/desktop/src-tauri/src/moonlight.rs) runs as a separate controller process. The host trusts its paired client certificates. The saved device entry alone cannot authorize control. [Display recovery](../apps/desktop/src-tauri/src/headless.rs) can activate an installed virtual display if the host has no active screen.

[Sharing.tsx](../apps/desktop/src/Sharing.tsx) handles the separate approval for text and microphone sharing. The [session manager](../apps/desktop/src-tauri/src/sharing/mod.rs) checks the selected Tailscale peer, saved pairing and Moonlight process on the controller and the local Sunshine streaming status on the host. The [encrypted transport](../apps/desktop/src-tauri/src/sharing/wire.rs) carries plain text in both directions and 16 kHz mono PCM from controller to host. Windows clipboard and audio handles stay on one worker thread per PC. The bounded queues close on cancellation or loss of the peer. See [session limits and permissions](security.md#clipboard-and-microphone-sharing).

### Internet support

The [support interface](../apps/desktop/src/support/) handles the invitation, verification, capture and session lifetime. The [relay](../services/relay/relay.py) forwards messages between the participants. The [Windows bridge](../apps/desktop/src-tauri/src/assistance.rs) handles approved input. This path does not require the personal pairing or agent code. See [Internet support](internet-support.md) for session limits and deployment.

### Advanced LAN

[Discovery](../apps/desktop/src-tauri/src/discovery.rs) locates nearby computers. The [agent](../apps/desktop/src-tauri/src/agent.rs) and [client](../apps/desktop/src-tauri/src/client.rs) handle optional management functions, including metrics, file transfer, power and terminal requests. Enabling personal access alone does not start the LAN agent. Existing LAN settings remain independent.

## Boundaries

Read the [security model](security.md) before changing any access decision. The [networking guide](networking.md) describes reachability and pairing. [ADR 0001](adr/0001-technology-stack.md) covers the original platform choice. See the [upstream policy](upstream.md) before modifying a bundled component.
