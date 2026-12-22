# NodeDesk Internet support

Use the [Windows x64 preview](https://github.com/berkkarabacak/nodedesk/releases/tag/v1.7.0-preview.1) on both PCs. Open **Internet support**. The default address comes from [the public directory](https://berkkarabacak.github.io/nodedesk/relay.json). Leave **Relay settings** blank unless you manage a separate relay.

## Help someone

1. The person sharing chooses **Create one-time code**. Send the code privately. Never post it in an issue or send it to someone who contacted you unexpectedly.
2. The helper enters it under **I’m helping** and clicks **Connect**. A code expires after five minutes and accepts one helper.
3. Compare the six digits over an independent call. If anything is wrong, decline. Once you confirm a match, choose **Share view only** for a window or screen, or **Allow remote control** for a single-monitor desktop. Select the screen in the picker. Windows requests separate confirmation for control.
4. **Switch to view only** revokes control. **Ctrl+Shift+F11** is the local emergency shortcut. **Stop sharing** ends the session. Sessions also end after one hour or a connection loss. Reconnecting needs new consent.

The helper can interact with your open apps and files when you grant control. Only accept people you trust. Internet support requires an awake, signed-in desktop with a working display. It does not provide login screen access, elevated prompts, audio, persistent access or a file or shell API. Saved LAN or VPN devices use separate private-network settings.

## What we tested

The Windows build checks a clean installation, launch and the optional host installation. The public relay check pairs two independent clients, rejects a reused invitation and delivers encrypted synthetic data. The browser test runs two app frontends with generated screen content and verifies consent, video, termination and revocation through a simulated Windows input bridge. Physical PC-to-PC control and independent security review remain outstanding.

## Run your own relay

These steps are for the server operator only. Both desktop clients connect out over secure WebSockets. The relay binds only to loopback. Do not publish Sunshine, RDP or the NodeDesk agent.

On Debian or Ubuntu with Python 3.9 or newer, use an ordinary user account.

```bash
mkdir -p ~/nodedesk-test && cd ~/nodedesk-test &&
curl -fL https://github.com/berkkarabacak/nodedesk/releases/download/relay-preview-1/nodedesk-relay.pyz -o relay.pyz &&
echo 'c62bdbd0acb0bcd3e956962109b906b911029d763d59d137b877e50935eecc33  relay.pyz' | sha256sum -c - &&
python3 relay.pyz --test-tunnel
```

For a temporary test the command downloads a pinned Cloudflare client and verifies its checksum. Enter the printed HTTPS base address on both PCs in **Relay settings**. Stopping the process closes this route. A restart generates a different address. [Quick Tunnels](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/) are for testing only.

## Keep a relay running

For automated setup on Debian or Ubuntu, see the [Tailscale Funnel deployment guide](../deploy/relay/README.md). For an existing reverse proxy, follow the manual procedure below.

Use a stable hostname with a TLS reverse proxy supporting WebSocket upgrades or a [named Cloudflare Tunnel](https://developers.cloudflare.com/tunnel/get-started/). The service below can run alongside the temporary test. First verify that 127.0.0.1 port 8787 is free and no existing NodeDesk service needs to be preserved. Review the [service unit](nodedesk-relay.service) and download it from the repository. From its directory, run the following as an administrator with sudo and the verified relay package in your own home directory.

```bash
set -e
echo "c62bdbd0acb0bcd3e956962109b906b911029d763d59d137b877e50935eecc33  $HOME/nodedesk-test/relay.pyz" | sha256sum -c -
sudo install -d -m 0755 /opt/nodedesk-relay
sudo install -m 0644 "$HOME/nodedesk-test/relay.pyz" /opt/nodedesk-relay/relay.pyz
sudo install -m 0644 nodedesk-relay.service /etc/systemd/system/nodedesk-relay.service
sudo systemctl daemon-reload
sudo systemctl enable --now nodedesk-relay.service
curl --retry 5 --retry-connrefused -fsS http://127.0.0.1:8787/v1/health
```

Publish the HTTPS hostname to the local HTTP service at `http://127.0.0.1:8787`. Keep the tunnel token private. Verify that `https://YOUR-HOST/v1/health` returns `NodeDesk relay v1` and test a session before retiring the previous endpoint. Use the HTTPS base address in both clients, or change the website's `public/relay.json` file if you operate the default directory. Leave out paths, query strings and credentials.

Stop the service with `sudo systemctl disable --now nodedesk-relay.service` and remove the matching public route when retiring it.

## Operating limits

This small preview has one process, in-memory invitations and a maximum of 32 sockets, including waiting clients. A connected pair uses two sockets. Set traffic limits and monitor usage at the edge before wider distribution. The relay cannot authenticate a person. Origin filtering and connection caps are only basic abuse controls. See the [security model](security.md) and [relay source](https://github.com/berkkarabacak/nodedesk/tree/relay-preview-1/services/relay).
