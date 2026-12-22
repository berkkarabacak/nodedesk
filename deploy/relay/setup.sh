#!/bin/bash
# NodeDesk dedicated relay + Tailscale Funnel. Usage: bash setup.sh [--local-only|--status|--stop]
# Runs the two services as separate, unprivileged accounts. No SSH keys, global
# Tailscale settings, OS routes, firewall rules or other installations are changed.
set -euo pipefail
export PATH=/usr/sbin:/usr/bin:/sbin:/bin
umask 077
fail() { echo "NodeDesk: $*" >&2; exit 1; }
[[ $EUID == 0 ]] || fail "Open a second administrator session and run as root."
[[ -d /run/systemd/system ]] || fail "This setup needs a running systemd."
[[ $# -le 1 ]] || fail "Pass only one option."
mode=${1:-install}
case "$mode" in install|--local-only|--status|--stop) ;; *) fail "Use --local-only, --status, --stop or no option." ;; esac
base=/opt/nodedesk-funnel
units=/etc/systemd/system
socket=/run/nodedesk-funnel/control.sock
url=http://127.0.0.1:8787
relay=nodedesk-relay.service
connector=nodedesk-funnel.service
marker='NodeDesk managed relay v1'
ts() { "$base/tailscale" --socket="$socket" "$@"; }
managed() {
  [[ -f $base/owner && ! -L $base && ! -L $base/owner && $(cat "$base/owner") == "$marker" &&
    $(stat -c %u:%a "$base") == 0:755 ]]
}
local_health() {
  [[ "$(curl -fsS --noproxy '*' --max-time 3 "$url/v1/health" 2>/dev/null)" == 'NodeDesk relay v1' ]]
}
public_address() {
  ts status --json | /usr/bin/python3 -I -c '
import json, re, sys
s = json.load(sys.stdin)
host = (s.get("Self") or {}).get("DNSName", "").rstrip(".").lower()
if s.get("BackendState") != "Running" or not re.fullmatch(r"[a-z0-9-]+(?:\.[a-z0-9-]+)+\.ts\.net", host):
    sys.exit("No active Tailscale address. Complete the server login first.")
print("https://" + host)'
}
if [[ $mode == --stop ]]; then
  managed || fail "No managed installation here."
  systemctl disable --now "$connector" "$relay"
  echo "Stopped both services. Local identity is retained. Remove the node in Tailscale to revoke it."
  exit 0
fi
if [[ $mode == --status ]]; then
  managed || fail "No managed installation here."
  systemctl is-enabled "$relay" "$connector"
  systemctl is-active "$relay" "$connector"
  local_health || fail "Local health check failed."
  ts funnel status
  echo "NodeDesk address: $(public_address)"
  exit 0
fi
for cmd in curl sha256sum systemctl stat tar flock install; do
  command -v "$cmd" >/dev/null || fail "Missing $cmd."
done
/usr/bin/python3 -I -c 'import sys; sys.exit(sys.version_info < (3,9))' || fail "Use Python 3.9 or newer."
exec 9>/run/nodedesk-funnel-install.lock
flock -n 9 || fail "Another setup is running."
case "$(uname -m)" in
  x86_64) arch=amd64; hash=260dac5f494b7cac5f15afcf52231295e225d7d4200d3cee5af8ba53bc6ccf60 ;;
  aarch64) arch=arm64; hash=1b73d75f98f3cbc86783b6a8354e1c1935946b025703311cf3dee2ba473b0c14 ;;
  *) fail "Supported server architectures are amd64 and arm64." ;;
esac
release=tailscale_1.106.5_$arch
relayhash=c62bdbd0acb0bcd3e956962109b906b911029d763d59d137b877e50935eecc33
tmp=$(mktemp -d /run/nodedesk-installer.XXXXXXXX)
trap 'rm -rf -- "$tmp"' EXIT
cd "$tmp"
fetch() {
  curl --proto '=https' --proto-redir '=https' --fail --silent --show-error --location \
    --connect-timeout 15 --max-time 240 --retry 2 -o "$2" "$1"
  echo "$3  $2" | sha256sum --check -
}
cat > "$relay" <<'RELAY'
[Unit]
Description=NodeDesk attended support relay
After=network.target

[Service]
Type=simple
DynamicUser=yes
ExecStart=/usr/bin/python3 -I -S /opt/nodedesk-funnel/relay.pyz --port 8787
Restart=on-failure
RestartSec=4
NoNewPrivileges=yes
PrivateTmp=yes
PrivateDevices=yes
ProtectSystem=strict
ProtectHome=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectControlGroups=yes
RestrictSUIDSGID=yes
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX
CapabilityBoundingSet=
MemoryMax=512M
TasksMax=32
UMask=0077

[Install]
WantedBy=multi-user.target
RELAY
cat > "$connector" <<'FUNNEL'
[Unit]
Description=NodeDesk dedicated Tailscale Funnel
Wants=network-online.target nodedesk-relay.service
After=network-online.target nodedesk-relay.service

[Service]
Type=simple
DynamicUser=yes
StateDirectory=nodedesk-funnel
StateDirectoryMode=0700
RuntimeDirectory=nodedesk-funnel
RuntimeDirectoryMode=0700
Environment=HOME=/var/lib/nodedesk-funnel
ExecStart=/opt/nodedesk-funnel/tailscaled --tun=userspace-networking --statedir=/var/lib/nodedesk-funnel --socket=/run/nodedesk-funnel/control.sock
Restart=on-failure
RestartSec=5
NoNewPrivileges=yes
PrivateTmp=yes
PrivateDevices=yes
ProtectSystem=strict
ProtectHome=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectControlGroups=yes
RestrictSUIDSGID=yes
CapabilityBoundingSet=
UMask=0077

[Install]
WantedBy=multi-user.target
FUNNEL

if managed; then
  for unit in "$relay" "$connector"; do
    [[ ! -L $units/$unit ]] && cmp -s "$unit" "$units/$unit" || fail "Existing $unit differs. Stopping to preserve it."
  done
  echo "$relayhash  $base/relay.pyz" | sha256sum --check -
else
  for path in "$base" "$units/$relay" "$units/$connector" /var/lib/nodedesk-funnel /run/nodedesk-funnel; do
    [[ ! -e $path && ! -L $path ]] || fail "Already in use: $path. No changes made."
  done
  for unit in "$relay" "$connector"; do
    [[ $(systemctl show -p LoadState --value "$unit") == not-found ]] || fail "$unit exists. No changes made."
  done
  /usr/bin/python3 -I -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",8787))' || fail "Loopback port 8787 is busy. Leave the current service in place."
  echo "Verifying the NodeDesk relay and the official Tailscale 1.106.5 archive..."
  fetch https://github.com/berkkarabacak/nodedesk/releases/download/relay-preview-1/nodedesk-relay.pyz relay.pyz "$relayhash"
  fetch "https://pkgs.tailscale.com/stable/$release.tgz" tailscale.tgz "$hash"
  tar -xzf tailscale.tgz --no-same-owner "$release/tailscale" "$release/tailscaled"
  mkdir -m 0755 "$base"
  install -m 0755 "$release/tailscale" "$release/tailscaled" "$base/"
  install -m 0644 relay.pyz "$base/"
  install -m 0644 "$relay" "$connector" "$units/"
  echo "$marker" > "$base/owner"
fi
systemctl daemon-reload
systemctl enable --now "$relay"
for attempt in {1..20}; do local_health && break; sleep 1; done
systemctl is-active --quiet "$relay" && local_health || fail "Check journalctl -u $relay on this server."
echo "NodeDesk relay healthy on loopback."
systemctl enable --now "$connector"
for attempt in {1..30}; do
  if [[ -S $socket ]] && ts status --json >/dev/null 2>&1; then break; fi
  sleep 1
done
systemctl is-active --quiet "$connector" && [[ -S $socket ]] || fail "Check journalctl -u $connector on this server."
[[ $mode != --local-only ]] || { echo 'Local services ready. No Tailscale login requested.'; exit 0; }
echo "Open the sign-in link yourself. Do not share sign-in or authorization links."
ts up --hostname=nodedesk-relay --accept-dns=false --accept-routes=false --ssh=false
echo "Approve Funnel in your browser if prompted. The relay hostname will be public."
ts funnel --bg --https=443 "$url"
address=$(public_address)
echo
echo "PUBLIC NODEDESK URL: $address"
echo "Share only that HTTPS address with the NodeDesk maintainer."
echo "This route is configured to resume after reboot. Keep the old test tunnel until the switch is verified."
if [[ $(curl -fsS --max-time 10 "$address/v1/health" 2>/dev/null) == 'NodeDesk relay v1' ]]; then
  echo "HTTPS health check succeeded."
else
  echo "Public HTTPS is not confirmed yet. DNS and certificate provisioning can take a few minutes."
fi
