# NodeDesk Security Model

## Voice control

[Voice control](voice.md) is off until started. The bundled helper uses fixed commands and Windows accessibility APIs in the signed-in session. A wake phrase and a spoken confirmation protect against some mistakes. They do not identify the speaker. Nearby speech and audio playback can trigger actions. Applications supply their own accessibility labels, so a navigation label cannot guarantee what a button does. Only confirm in trusted windows.

Speech recognition and speech playback use local components. RDP can carry the microphone and playback between the two computers. Selected text and window titles can be heard by others. No transcript is sent to the UI. Confirmed notes are new text files in Documents and can sync with your storage provider. Stop before working with secrets. Pausing leaves the microphone open for the resume and stop commands.

## Windows Remote Desktop

The built-in Windows Remote Desktop client handles sign-in, resource permission prompts and disconnection. NodeDesk only opens Windows Settings on request. Enabling Remote Desktop allows authorized Windows accounts to sign in to that PC. Keep Network Level Authentication enabled and use a trusted network. Never forward port 3389 on your router.

A direct name resolves to a private IPv4 address. Signed-in device selection rechecks the Tailscale device ID and address. The generated profile contains the selected address and resource settings. NodeDesk requests no drives, cameras, printers, smart cards, COM ports or WebAuthn redirection. It makes no changes to Windows trust settings or saved credentials. A temporary profile is removed on normal client exit while NodeDesk stays open. It can remain in the user’s temporary folder if either process is interrupted. **Remember this PC** saves only the entered direct address or name in local app storage. Windows can retain its own connection history.

Confirm the destination and any certificate warnings before sharing. Only enable the microphone or clipboard for a trusted PC. Windows may share files and existing clipboard content. These permissions apply to the Windows connection and are separate from the text-only stream bridge. Close the Windows Remote Desktop window to disconnect. Closing NodeDesk alone does not end the Windows session.

## My computers in the Windows preview

NodeDesk uses the installed Tailscale client to sign in through your browser and to find computers. If it is missing, the first sign-in button requests approval to download the Windows MSI directly from Tailscale. NodeDesk checks the pinned SHA-256 before running Windows Installer. Your network membership, login and device metadata are handled by Tailscale. Its [terms](https://tailscale.com/terms) apply. NodeDesk stores local device identifiers and addresses for saved pairings. It does not ask for your account password.

The list includes eligible Windows peers belonging to the same Tailscale user. The personal pairing and connection actions look up an online peer by its stable ID before opening Moonlight. Pairing also requires approval at the host. In managed mode, NodeDesk accepts one pending Sunshine request at a time, checks that its source matches an online Windows peer on your account, and submits the PIN for that request. Existing Sunshine installations may require approval in their own dashboard.

**Treat a paired controller like a key to your desktop.** Sunshine trusts client certificates independently of the NodeDesk list or Tailscale account. A paired controller can reconnect over another reachable network, including the local LAN. The host service stays installed when NodeDesk closes. Do not forward Sunshine or agent ports on the router. Personal setup does not start the optional LAN file and command agent. Existing LAN sharing settings are independent.

To remove access, choose **Revoke all pairings on this PC** on the host. This removes every Sunshine client, including LAN clients, and interrupts active Sunshine sessions. For an externally managed host, use Sunshine’s own dashboard. Remove a lost computer in Tailscale as well. If you enabled **Keep connected**, turn it off to stop Tailscale staying connected after Windows sign-out. Remove Sunshine and Tailscale separately in Windows if you no longer need them.

### Clipboard and microphone sharing

Both options are off by default in each **My computers** session. The controller needs an active stream to a saved Windows PC on the same Tailscale account. In NodeDesk on the host, select the controller, choose **Review request** and check the requested features. Compare all six digits on both PCs. Choose **Cancel** if anything differs. Sharing starts only after **Allow**. Requests expire after two minutes.

Only a sharing request opens a temporary listener on the controller’s Tailscale IP, TCP 47804. Do not forward this port on your router. NodeDesk uses `snow` with `Noise_NN_25519_ChaChaPoly_BLAKE2s` to encrypt the connection. The six digits let you verify the handshake, including the requested features. A paired controller can operate the host desktop, so approval there does not prove a separate person is present.

- **Clipboard** copies new plain text both ways, up to 60 KiB per item in UTF-8. Existing contents, files and images stay local. Copied passwords and other secrets can transfer. Stopping leaves any received text on the Windows clipboard.
- **Microphone** sends the controller’s default microphone to **CABLE Input** on the host. The host needs the optional [VB-CABLE driver](https://vb-audio.com/Cable/). Apps using **CABLE Output** can hear or record that audio. NodeDesk does not save audio.

Choose **Stop sharing** on either PC. Sharing also ends on disconnect or after four hours. A new session requires fresh approval.

## Internet support in the Windows preview

Both computers make outbound WebSocket connections to the relay. This mode accepts one helper per invitation and requires the person at the sharing PC to approve each session. A fresh installation can use it without enabling the private network agent. Existing local sharing settings remain in effect independently.

The invitation is a private, randomly generated 16-character code. The clients derive a room identifier and a separate secret with PBKDF2-SHA256. They combine the secret with ephemeral P-256 ECDH and the ordered public keys using HKDF-SHA256. Each direction has an AES-GCM key and a monotonically increasing message counter. Both clients must authenticate encrypted messages before the verification step. Check the six digits on a separate call before sharing. Anyone who learns the invitation can try to join until it expires or is used.

The relay forwards encrypted content. The service and network providers can observe connection metadata such as timing, traffic volume and addresses. The preview uses a temporary tunnel. This protocol has not been independently audited. Avoid sharing sensitive content during testing.

An approved controller can interact with apps, make changes and access whatever the signed-in user can access through the desktop. Native input requires an explicit confirmation and a short local permission renewed during the session. The sharing PC can revoke control with **Ctrl+Shift+F11** or end the session with **Stop sharing**. The session ends on disconnect or timeout. Closing a session cannot undo actions taken while access was granted.

See [deployment, scope and test limits](internet-support.md) and the [preview source](https://github.com/berkkarabacak/nodedesk/tree/v1.8.0-preview.1/apps/desktop/src/support).

## Saved devices on private networks

Protection depends on the channel.

| Channel | What it carries | Protection |
|---|---|---|
| **Streaming** (Sunshine ↔ Moonlight) | video, audio, input | Upstream: certificate-pinned pairing and encrypted transport, unchanged by NodeDesk |
| **Session sharing** (My computers) | plain text, microphone | Noise over Tailscale with per-session approval |
| **Agent** (NodeDesk's own) | metrics, power actions, file transfer, remote terminal | Signed requests over plain HTTP on the LAN/tailnet — see below |

## Trust model

Users see exactly one security concept: **Trusted Computers**.

- No unauthenticated remote-desktop access, ever.
- Pairing = explicit user approval on both devices, backed by the upstream
  Sunshine/Moonlight certificate handshake.
- Forgetting a computer deletes its stored access code from this machine.

## The agent channel

The agent is the powerful part of NodeDesk: it can run commands, move files
and power the machine off. It is worth being precise about how it is guarded.

**Authentication.** Every request carries an HMAC-SHA256 over its method, path,
query, timestamp, nonce and body digest, keyed by the host's access code. The
access code itself is **never transmitted**. Someone capturing traffic learns a
signature over one specific request, which authorizes nothing else.

**Replay.** Timestamps more than 120 seconds from the host clock are rejected,
and every nonce is accepted exactly once. A captured request cannot be sent
twice.

**Guessing.** Access codes are 12 characters from a 32-symbol alphabet (~60
bits). After 10 failed attempts a peer is locked out for a minute, so an online
search is not viable.

**Rotation.** Regenerating the access code takes effect on the running listener
immediately. The previous code stops working at once, without a restart.

**File access.** Paths arriving from the network are resolved and confined
before they reach the filesystem: reads to the user's own folders, writes to
the incoming-transfer folder only. Traversal (`..`, mixed separators, symlinks
pointing outward) is rejected.

**What the agent channel does _not_ do.** Its payloads are **not encrypted**.
The signature proves who sent a request and that it was not altered, but an
observer on the same LAN segment can read file contents in transit and see
which commands are run. Treat the agent channel as authenticated and
tamper-evident, not confidential. For confidentiality across an untrusted
network, run NodeDesk over Tailscale, which encrypts the path end to end.
*Planned: TLS with per-device certificates on the agent channel, which would
remove this caveat.*

## Mechanisms

| Area | Approach | Status |
|---|---|---|
| Pairing | Upstream certificate exchange; approval UX simplified, cryptography unchanged | Implemented |
| Streaming transport | Encrypted by upstream Sunshine/Moonlight | Implemented |
| Agent transport | Signed, replay-protected, throttled; **not encrypted** | Implemented |
| Credential storage | OS secure storage — for this host's code and every remote host's code. Windows Credential Manager, macOS Keychain, and Secret Service (GNOME Keyring / KWallet) on Linux | Implemented |
| Path confinement | Network-supplied paths confined to shared folders | Implemented |
| Upstream downloads | Origin-verified against the expected GitHub repository before an installer is written or run | Implemented |
| Diagnostic exports | Contain no credentials, keys, tokens or clipboard contents | Implemented |
| Internet exposure | LAN-first. Tailscale (optional) for remote access. NodeDesk does **not** silently expose the host to the public internet | Implemented |
| Release signing | Windows/macOS binaries are **unsigned** in v1.x | *Planned* |
| Update verification | The Windows app updates itself. It runs a setup file only if it is signed with the key in [`update.pub`](../apps/desktop/src-tauri/update.pub) for exactly the announced, newer version. Windows itself still shows the EXE as unsigned | Implemented |
| Session audit log | Per-session logging of agent actions | *Planned* |

## Threat model

| Threat | Mitigation | Status |
|---|---|---|
| Rogue device on LAN attempts pairing | Explicit approval on the *host* screen; no silent pairing | Implemented |
| Attacker guesses the access code | ~60-bit code; lockout after 10 failures | Implemented |
| Attacker sniffs the code off the wire | The code is never transmitted; only per-request signatures are | Implemented |
| Attacker replays a captured request | Timestamp window plus single-use nonces | Implemented |
| Attacker reads file contents off the wire | **Not mitigated** — the agent channel is not encrypted; use Tailscale | *Planned (TLS)* |
| Compromised code used to read the whole disk | Reads confined to the user's folders, writes to the incoming folder | Implemented |
| Stolen credentials | Codes in OS secure storage; forgetting a host deletes its code, regenerating invalidates it immediately | Implemented |
| Tampered upstream installer URL | Asset origin verified against the expected GitHub repository | Implemented |
| Unexpected Windows component contents | Packaging checks pinned SHA-256 values for the Sunshine MSI and Moonlight archive. The app checks the Sunshine and Tailscale installers again before use. Review hash updates separately. | Windows preview |
| Malicious NodeDesk update | A changed or older setup file fails the signature check and is deleted. Someone with the private update key, or able to run the publish workflow, could still ship one. The first manual download has only its checksum | Implemented for automatic updates |
| Virtual display driver risk | NodeDesk opens the third-party release page. The user chooses whether to obtain and install the driver. | External component |

### A note on Linux

Secure storage on Linux is provided by a Secret Service daemon — GNOME Keyring
or KWallet — which desktop installs normally have running. On a system without
one (a bare server, some minimal window managers), NodeDesk will report that no
secure credential store is available and refuse to save an access code, rather
than falling back to writing it somewhere unprotected.

## Reporting

See [SECURITY.md](../SECURITY.md) for coordinated vulnerability disclosure.
