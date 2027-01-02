"""Puts SkyCUA on a rented computer at Modal and makes the one line that NodeDesk needs. setup.ps1 starts this.

It can run again at any time. What is there already stays, and the line from last time goes on working.
"""
import json
import os
import subprocess
import sys
import time
import urllib.error
import urllib.request
import webbrowser

APP, SERVER = "nodedesk-skycua", "SkyCua"
LIMIT = "https://modal.com/settings/usage"
# A start takes about five minutes. The first one has more to prepare.
PATIENCE, AGAIN = 30 * 60, 10


def say(text=""):
    print(text, flush=True)


def modal(*what, quiet=False):
    """Modal's own program. It says itself what it does and what goes wrong."""
    out = {"stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL} if quiet else {}
    return subprocess.run([sys.executable, "-m", "modal", *what], **out).returncode == 0


class NoWayOn(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *_):
        return None  # The key goes to this address and to no other.


def ask(address, key=None):
    """What the computer says: a status, and whether the AI is ready. 0 if it says nothing."""
    question = urllib.request.Request(address + "/readyz", headers={"Authorization": f"Bearer {key}"} if key else {})
    try:
        with urllib.request.build_opener(NoWayOn).open(question, timeout=60) as answer:
            status, body = answer.status, answer.read()
    except urllib.error.HTTPError as error:
        status, body = error.code, error.read()
    except OSError:
        return 0, {}
    try:
        state = json.loads(body)
    except ValueError:
        state = {}
    return status, state if isinstance(state, dict) else {}


def wait(address, key):
    """Starts the AI once, because only then it is sure that it works."""
    began = time.monotonic()
    while time.monotonic() - began < PATIENCE:
        status, state = ask(address, key)
        if status == 200 and state.get("ready") is True:
            return True
        if status in (401, 403) or state.get("status") == "failed":
            return False
        minutes = int((time.monotonic() - began) / 60)
        print(f"\r   It starts. {minutes} min", end="", flush=True)
        time.sleep(AGAIN)
    return False


def refused(address):
    """What somebody without a key gets. It has to be 401. A new address needs a moment until it is known."""
    for _ in range(12):
        status, _ = ask(address)
        if status in (200, 401, 503):
            break
        time.sleep(AGAIN)
    return status


def copied(text):
    try:
        return sys.platform == "win32" and subprocess.run(["clip"], input=text.encode("ascii")).returncode == 0
    except OSError:
        return False


def main():
    import modal as client

    here = os.path.join(os.path.dirname(os.path.abspath(__file__)), "skycua_modal.py")
    say("This puts SkyCUA on a computer that you rent at Modal. It is off when you do not use it.")
    say("While it is on, it costs about 4 US dollars an hour. Modal gives you 30 dollars a month for nothing.")
    say()
    say("1. Your account at Modal")
    if not modal("token", "info", quiet=True):
        say("   Your browser opens. Sign in there, or make an account.")
        if not modal("token", "new"):
            return "That did not work. Run this again."
    say("   Signed in.")
    say()
    say("2. Your limit")
    say(f"   Your browser opens {LIMIT}")
    say("   Add a card if Modal wants one, and set the spend limit to 0 dollars, or as low as it goes.")
    say("   Modal then stops the computer when the free 30 dollars of a month are used up.")
    webbrowser.open(LIMIT)
    input("   Done? Press Enter. Up to here nothing has cost anything. To stop, close this window. ")
    say()
    say("3. The AI. It is 57 GB and goes from its makers straight to Modal, so this can take half an hour.")
    if not modal("run", f"{here}::fetch") or not modal("deploy", here):
        return "Modal could not do that. The reason is above. Run this again when it is solved."
    address = client.Server.from_name(APP, SERVER).get_url()
    if not address:
        return "Modal gave no address. Run this again."
    address = address.rstrip("/")
    say()
    say("4. The key. Only who has it can use the AI.")
    if (status := refused(address)) != 401:
        if status in (200, 503):
            modal("app", "stop", APP, "--yes")
            return "Modal let somebody in without a key, so the AI is off again. Please tell us, at github.com/berkkarabacak/nodedesk/issues."
        return f"The address does not answer yet ({status}). Run this again in a few minutes."
    token = client.Workspace.from_context().proxy_tokens.create(name="NodeDesk")
    key = f"{token.token_id}.{token.token_secret}"
    say("   Modal turns away everybody who has no key.")
    say()
    say("5. The first start. It takes longer than the later ones, which need about five minutes.")
    works = wait(address, key)
    say()
    if not works:
        return f"The AI did not start. https://modal.com/apps shows under {APP} what it says. Run this again when it is solved."
    line, place = f"{address}#{key}", "Settings, AI helper, SkyCUA"
    say("   It works. It turns itself off after three minutes.")
    say()
    say("This line is the key for NodeDesk. Give it to nobody:")
    say()
    say(line)
    say()
    say(f"It is copied. Paste it in NodeDesk under {place}." if copied(line) else f"Copy it into NodeDesk under {place}.")


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        sys.exit("Stopped.")
