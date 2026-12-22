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

## Internet support

Both clients connect out to the same HTTPS relay over secure WebSockets. The default comes from the [public directory](../website/public/relay.json). An invitation expires after five minutes. Each new session needs a new invitation and approval. If the test server is offline, use a trusted [self-hosted relay](../deploy/relay/README.md) on both sides. See [session limits](internet-support.md).

## Advanced LAN

The [discovery code](../apps/desktop/src-tauri/src/discovery.rs) uses UDP broadcast on port 47800 by default. Broadcasts generally stay on the local subnet. A manually added address still needs a reachable network path. The optional agent defaults to TCP 47801 and has its own access code. Agent traffic is authenticated but lacks transport encryption. Keep it on a trusted network.

Pairing persists across ordinary disconnects. The agent code and Sunshine client certificate grant different permissions. Only provide the former when you intend to grant the corresponding management actions.
