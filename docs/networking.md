# Networking and troubleshooting

Choose a mode based on who is at the other computer. Leave router ports for Sunshine, the NodeDesk agent and RDP closed.

## Windows Remote Desktop

Use the first-screen **Windows Remote Desktop** option with a reachable PC on your LAN or private network. The direct path works without a NodeDesk account, Tailscale, Sunshine or a third-party audio driver. For a computer on another network, an existing private network route is required. Do not expose RDP to the public internet.

| Symptom | First check |
| --- | --- |
| The host has no Remote Desktop switch | Windows Home can connect out. Hosting requires Windows Pro, Enterprise, Education or Server. Use My computers for screen streaming on Home. |
| The PC name fails | Enter the current private IPv4 address. Public addresses, custom ports and IPv6 destinations are unsupported in this mode. |
| A resource is missing | Request it before connecting, then approve it in the Windows prompt after checking the destination. Reconnect if you missed the prompt. Windows policy may restrict microphone or clipboard access. |
| No microphone signal | Check microphone privacy permissions on the local PC and choose the redirected input in the remote app. Test the input meter before a call. |
| The remote screen locks | Windows manages RDP sessions. Use Internet support for a shared view with a friend. |

See [Microsoft’s setup guide](https://learn.microsoft.com/en-us/windows-server/remote/remote-desktop-services/remotepc/remote-desktop-allow-access) and [RDP file warnings](https://learn.microsoft.com/en-us/windows-server/remote/remote-desktop-services/remotepc/understanding-security-warnings).

## My computers

Use the same personal Tailscale account on both Windows PCs. NodeDesk uses the installed Tailscale CLI to find eligible Windows devices. **Online** reflects the device's network status. It does not confirm that Sunshine is running or a display is available.

| Symptom | First check |
| --- | --- |
| The other PC is missing | Confirm the same personal account on both PCs and refresh. Shared, tagged and expired nodes are excluded. Check that the device has a private Tailscale IPv4 address. |
| Online but unable to pair | On the host, select **Allow access → Enable hosting** and confirm the service is running. Close other pairing windows, then choose **Pair** on the controller. |
| The PIN is refused | Enter the digits shown by the controller on the host. A managed host expects one pending request from an eligible online PC. An existing Sunshine account may need its own local dashboard. |
| Saved device fails to connect | Check the host, display, network and pairing status. If the device identity or address changed or trust was revoked, choose **Pair again**. |
| Closing the lid stops the session | Check Windows power settings and the active display. Run the [two-PC test](testing.md#two-pc-check) before depending on unattended use. |
| Access should end permanently | On the host revoke all Sunshine pairings. Remove lost devices in Tailscale too. See [security](security.md). |

### Session sharing

Open **My computers** on both Windows PCs running the same Windows preview. The controller must have a personal desktop connection to that saved PC. Select **Start sharing** on the controller, then **Review request** on the host. Compare the six digits and select **Allow** on the host.

| Symptom | First check |
| --- | --- |
| Review cannot find the request | Check the selected PC and the two-minute request timer. If needed, check the Tailscale policy and Windows firewall for TCP 47804 from the host’s Tailscale address to the controller’s Tailscale address. Keep the port closed on the router. |
| Nothing pastes | Copy fresh plain text under 60 KiB after approval. Try a short line in Notepad. Private clipboard formats, images and file lists are skipped. |
| Microphone approval is disabled | For a microphone without a virtual audio device, disconnect the stream and choose Windows Remote Desktop. A Moonlight stream needs a pre-existing, enabled VB-CABLE endpoint for microphone forwarding. |
| No microphone signal in a call | Confirm Windows allows desktop apps to use the controller’s default microphone. Select **CABLE Output** as the input in the remote app. Leave normal speakers selected. After changing devices, stop sharing and start a fresh request. |

See the [session limits](security.md#clipboard-and-microphone-sharing) and [manual test](testing.md#clipboard-and-microphone-checks).

## Internet support

Both clients connect out to the same HTTPS relay over secure WebSockets. The default comes from the [public directory](../website/public/relay.json). An invitation expires after five minutes. Each new session needs a new invitation and approval. If the test server is offline, use a trusted [self-hosted relay](../deploy/relay/README.md) on both sides. See [session limits](internet-support.md).

## Advanced LAN

The [discovery code](../apps/desktop/src-tauri/src/discovery.rs) uses UDP broadcast on port 47800 by default. Broadcasts generally stay on the local subnet. A manually added address still needs a reachable network path. The optional agent defaults to TCP 47801 and has its own access code. Agent traffic is authenticated but lacks transport encryption. Keep it on a trusted network.

Pairing persists across ordinary disconnects. The agent code and Sunshine client certificate grant different permissions. Only provide the former when you intend to grant the corresponding management actions.
