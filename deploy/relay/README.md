# NodeDesk on Debian or Ubuntu with Tailscale Funnel

This is the server setup. Friends only install the [Windows preview](https://berkkarabacak.github.io/nodedesk/). Use a systemd server with Python 3.9+, curl and x86-64 or ARM64. The server owner needs a Tailscale account and authority to enable Funnel. The hostname is public. [Funnel bandwidth is limited](https://tailscale.com/docs/features/tailscale-funnel). Test video quality before using this for a larger group.

## Installation

Keep an existing preview tunnel running during the transition. In a second root session, [review setup.sh](https://github.com/berkkarabacak/nodedesk/blob/bfed2144101589ac59f21fe8de5cd178a7731792/deploy/relay/setup.sh) and run the following.

```bash
cd /root &&
curl -fsSL https://raw.githubusercontent.com/berkkarabacak/nodedesk/bfed2144101589ac59f21fe8de5cd178a7731792/deploy/relay/setup.sh -o nodedesk-setup.sh &&
echo '0bf56cea46ec33ab284c52f28442275663c6db86b2641f74a4cbc6db0ace1916  nodedesk-setup.sh' | sha256sum -c - &&
bash nodedesk-setup.sh
```

Sign in at the link shown by Tailscale. Enable HTTPS, MagicDNS and Funnel if prompted. Keep those approval URLs private. You can resume setup by rerunning the last command. Wait for the final **PUBLIC NODEDESK URL** ending in `.ts.net`. Check it from a different network by appending `/v1/health`. Expect `NodeDesk relay v1`. The correct value for both clients under **Relay settings** is the HTTPS base address without a path.

Two restricted systemd services start at boot. One runs the verified Python relay on 127.0.0.1 port 8787. The other uses a dedicated userspace Tailscale daemon with separate state and control socket. It does not enable SSH or change the host's route or DNS settings. Tailscale Funnel exposes the relay publicly. The NodeDesk operator and contributors receive no administrative access. See [Funnel restart behavior](https://tailscale.com/docs/reference/tailscale-cli/funnel) and [device key expiry](https://tailscale.com/docs/features/key-expiry). Monitor the key expiry date and renew before it expires. The service does not auto-update the pinned binaries.

## Operations

Run these as root. The status command reports the relay and connector state. The stop command disables both services and retains the Tailscale identity.

```bash
bash /root/nodedesk-setup.sh --status
# Only to take this relay offline
bash /root/nodedesk-setup.sh --stop
```

To start the services again, run `bash /root/nodedesk-setup.sh`. For permanent decommissioning remove the matching machine from Tailscale after stopping it. Never publish state files, approval links or service logs containing login information.

## Switching the public directory

1. Set the public HTTPS base URL in `deploy/relay/candidate.json` on `preview/windows-setup`. Only a validated Tailscale hostname is accepted. This does not change the desktop default.
2. Require the internet support check to pass. It verifies TLS health, two encrypted clients, rejection of a second helper, consent, synthetic screen changes, simulated input and disconnect.
3. Switch `website/public/relay.json` on `main`. Verify the published address after Pages finishes. Clear the candidate to null and run the internet check through the public directory. Leave both routes available during the transition so existing sessions can finish.
4. If the new route fails, restore the previous working address while it remains available. A stopped Quick Tunnel cannot reclaim its old name.
