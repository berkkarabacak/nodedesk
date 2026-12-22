# One-time support relay

This Python service forwards messages between participants in Internet support. My computers uses a separate private connection. See the [security model](../../docs/security.md) and [operating limits](../../docs/internet-support.md).

## Local checks

With Python 3.11, start in `services/relay`. The [packaging workflow](../../.github/workflows/relay.yml) runs the same tests and builds the standalone Python archive.

```bash
python3 -m venv .venv
. .venv/bin/activate
python -m pip install websockets==15.0.1
python -B -m unittest -v test_relay
python relay.py --port 8787
```

From another terminal, run `curl -fsS http://127.0.0.1:8787/v1/health`. Stop the local process with Ctrl+C. Keep generated archives, logs and service state out of the repository.

## Deployment

The optional [Debian and Ubuntu deployment](../../deploy/relay/README.md) uses a separate outbound connector. Both participants must use the same trusted relay. Check the [browser and relay workflow](../../.github/workflows/support-check.yml) before changing the public directory.
