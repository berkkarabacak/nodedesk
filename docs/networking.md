# Networking and troubleshooting

Choose a mode based on who is at the other computer. Leave router ports for Sunshine, the NodeDesk agent and RDP closed.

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

Open **My computers** on both Windows PCs running the 1.6 preview. The controller must have a personal desktop connection to that saved PC. Select **Start sharing** on the controller, then **Review request** on the host. Compare the six digits and select **Allow** on the host.

| Symptom | First check |
| --- | --- |
| Review cannot find the request | Check the selected PC and the two-minute request timer. If needed, check the Tailscale policy and Windows firewall for TCP 47804 from the host’s Tailscale address to the controller’s Tailscale address. Keep the port closed on the router. |
| Nothing pastes | Copy fresh plain text under 60 KiB after approval. Try a short line in Notepad. Private clipboard formats, images and file lists are skipped. |
| Microphone approval is disabled | Install [standard VB-CABLE](https://vb-audio.com/Cable/) on the remote PC. Extract the package, run setup as administrator and restart Windows. Keep both CABLE endpoints enabled and their names unchanged. |
| No microphone signal in a call | Confirm Windows allows desktop apps to use the controller’s default microphone. Select **CABLE Output** as the input in the remote app. Leave normal speakers selected. After changing devices, stop sharing and start a fresh request. |

See the [session limits](security.md#clipboard-and-microphone-sharing) and [manual test](testing.md#clipboard-and-microphone-checks).

## Internet support

Both clients connect out to the same HTTPS relay over secure WebSockets. The default comes from the [public directory](../website/public/relay.json). An invitation expires after five minutes. Each new session needs a new invitation and approval. If the test server is offline, use a trusted [self-hosted relay](../deploy/relay/README.md) on both sides. See [session limits](internet-support.md).

## Advanced LAN

The [discovery code](../apps/desktop/src-tauri/src/discovery.rs) uses UDP broadcast on port 47800 by default. Broadcasts generally stay on the local subnet. A manually added address still needs a reachable network path. The optional agent defaults to TCP 47801 and has its own access code. Agent traffic is authenticated but lacks transport encryption. Keep it on a trusted network.

Pairing persists across ordinary disconnects. The agent code and Sunshine client certificate grant different permissions. Only provide the former when you intend to grant the corresponding management actions.
