"""Two outbound WebSockets. Pair once, forward ciphertext, forget on disconnect."""
import argparse
import asyncio
import hashlib
import os
import platform
import re
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

from websockets.asyncio.server import serve
from websockets.exceptions import ConnectionClosed

ORIGINS = ("http://tauri.localhost", "https://tauri.localhost", "tauri://localhost")
ROOM = re.compile(r"(host|join):([a-f0-9]{32})")
LEASE = 300
SESSION = 3600
MIB = 1024 * 1024


class Relay:
    def __init__(self, *, capacity=32, waiting=LEASE, session=SESSION):
        self.rooms = {}
        self.active = set()
        self.capacity = capacity
        self.waiting = waiting
        self.session = session
        self.arrivals = []

    def request(self, ws, request):
        if request.path == "/v1/health":
            return ws.respond(200, "NodeDesk relay v1\n")
        if request.path != "/v1/session":
            return ws.respond(404, "Not found\n")
        now = time.monotonic()
        self.arrivals = [t for t in self.arrivals if now - t < 60]
        if len(self.arrivals) >= 180 or len(self.active) >= self.capacity:
            return ws.respond(429, "Relay busy\n")
        self.arrivals.append(now)

    async def handle(self, ws):
        if len(self.active) >= self.capacity:
            await ws.close(1013, "Relay busy")
            return
        self.active.add(ws)
        ws.other = None
        key = None
        try:
            intro = await asyncio.wait_for(ws.recv(), 8)
            match = ROOM.fullmatch(intro) if isinstance(intro, str) else None
            if not match:
                await ws.close(1008, "Invalid invitation")
                return
            role, key = match.groups()
            if role == "host":
                if key in self.rooms:
                    await ws.close(1008, "Create a new invitation")
                    return
                ws.ready = asyncio.Event()
                self.rooms[key] = ws
                await ws.send("waiting")
                # A host must not send any data until a helper has joined.
                wait = asyncio.create_task(ws.ready.wait())
                closed = asyncio.create_task(ws.wait_closed())
                try:
                    done, _ = await asyncio.wait([wait, closed], timeout=self.waiting,
                                                 return_when=asyncio.FIRST_COMPLETED)
                    if not done:
                        await ws.close(1008, "Invitation expired")
                        return
                    if closed in done:
                        return
                finally:
                    for task in (wait, closed):
                        task.cancel()
                    await asyncio.gather(wait, closed, return_exceptions=True)
            else:
                host = self.rooms.pop(key, None)
                if host is None:
                    await ws.close(1008, "Code expired or unavailable")
                    return
                host.other, ws.other = ws, host
                await host.send("paired")
                await ws.send("paired")
                host.ready.set()
            await asyncio.wait_for(self.forward(ws, role), self.session)
        except (ConnectionClosed, asyncio.TimeoutError):
            pass
        finally:
            self.active.discard(ws)
            if key and self.rooms.get(key) is ws:
                del self.rooms[key]
            if ws.other is not None:
                other, ws.other = ws.other, None
                other.other = None
                await other.close(1000, "Session ended")

    async def forward(self, ws, role):
        peer = ws.other
        if peer is None:
            return
        started = time.monotonic()
        count = size = 0
        async for data in ws:
            now = time.monotonic()
            if now - started >= 1:
                started, count, size = now, 0, 0
            if not isinstance(data, bytes) or not data:
                await ws.close(1008, "Binary packets required")
                return
            count += 1
            size += len(data)
            if count > 250 or size > (3 * MIB if role == "host" else 128 * 1024):
                await ws.close(1008, "Traffic limit reached")
                return
            await asyncio.wait_for(peer.send(data), 5)


def listener(relay, port, *, origins=ORIGINS):
    return serve(relay.handle, "127.0.0.1", port, process_request=relay.request,
                 origins=origins, server_header=None, compression=None,
                 close_timeout=2, max_size=512*1024, max_queue=4,
                 ping_interval=15, ping_timeout=20)


def cloudflared():
    builds = {
        "x86_64": ("amd64", "55a73f40dfac9bee4a3bde83d8e8ff9364ba35816c4921adca949dc4fb9ba3ef"),
        "aarch64": ("arm64", "113022beb797eb4bb1fa4a32f451aac7ea013dbfad1a55ee22b59c424bf2d373"),
    }
    if sys.platform != "linux" or platform.machine() not in builds:
        raise SystemExit("The test tunnel needs x64 or arm64 Linux.")
    arch, digest = builds[platform.machine()]
    root = Path.home() / ".cache" / "nodedesk-relay"
    root.mkdir(mode=0o700, parents=True, exist_ok=True)
    binary = root / ("cloudflared-2026.12.0-" + arch)
    if binary.is_file() and hashlib.sha256(binary.read_bytes()).hexdigest() == digest:
        return binary
    url = "https://github.com/cloudflare/cloudflared/releases/download/2026.12.0/cloudflared-linux-" + arch
    print("Downloading the Cloudflare test tunnel client and checking SHA-256.", flush=True)
    with urllib.request.urlopen(url, timeout=90) as response:
        data = response.read(100*MIB)
    if hashlib.sha256(data).hexdigest() != digest:
        raise SystemExit("Tunnel download failed integrity check.")
    with tempfile.NamedTemporaryFile(dir=root, delete=False) as out:
        out.write(data)
    os.chmod(out.name, 0o700)
    os.replace(out.name, binary)
    return binary


async def tunnel(port):
    binary = await asyncio.to_thread(cloudflared)
    # An isolated config directory avoids touching an existing named tunnel.
    with tempfile.TemporaryDirectory() as home:
        proc = await asyncio.create_subprocess_exec(
            str(binary), "tunnel", "--no-autoupdate", "--protocol", "http2",
            "--url", f"http://127.0.0.1:{port}", stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT, env={**os.environ, "HOME": home})
        try:
            async for line in proc.stdout:
                msg = line.decode(errors="replace")
                hostname = re.search(r"https://[a-z0-9-]+\.trycloudflare\.com\b", msg)
                if hostname:
                    print("\nNodeDesk test relay:", hostname[0], flush=True)
                    print("Keep this running. Share just the public URL with the app maintainer.", flush=True)
                elif "Registered tunnel connection" in msg:
                    print("Tunnel connected.", flush=True)
                elif " ERR " in msg or "failed to" in msg.lower():
                    print(msg.strip(), file=sys.stderr)
            raise SystemExit(f"Test tunnel stopped (exit {await proc.wait()}).")
        finally:
            if proc.returncode is None:
                proc.terminate()
                try:
                    await asyncio.wait_for(proc.wait(), 6)
                except asyncio.TimeoutError:
                    proc.kill()
                    await proc.wait()


async def run(port, quick):
    async with listener(Relay(), port) as server:
        port = server.sockets[0].getsockname()[1]
        print(f"NodeDesk relay listening on http://127.0.0.1:{port} (Ctrl+C to stop).", flush=True)
        if quick:
            await tunnel(port)
        else:
            await server.serve_forever()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--test-tunnel", action="store_true", help="Start an outbound Cloudflare Quick Tunnel for testing")
    parser.add_argument("--port", type=int, help="Loopback port. Defaults to 8787, or an unused port with --test-tunnel.")
    args = parser.parse_args()
    if args.test_tunnel and hasattr(os, "geteuid") and os.geteuid() == 0:
        raise SystemExit("Run the test relay as an ordinary user without sudo.")
    try:
        asyncio.run(run(args.port if args.port is not None else (0 if args.test_tunnel else 8787), args.test_tunnel))
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
