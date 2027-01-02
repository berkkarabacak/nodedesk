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
# So long a new key may still be unknown to the computer that looks at it.
KNOWN = 3 * 60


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
    """Starts the AI once, because only then it is sure that it works. Returns what is wrong, if something is."""
    began, turned_away = time.monotonic(), None
    while (now := time.monotonic()) - began < PATIENCE:
        status, state = ask(address, key)
        if status == 200 and state.get("ready") is True:
            return None
        if state.get("status") == "failed":
            return "The AI did not start."
        refused = 400 <= status < 500 and status not in (408, 429)
        turned_away = (turned_away or now) if refused else None
        if turned_away and now - turned_away >= KNOWN:
            return f"Modal does not take the new key ({status})."
        print(f"\r   It starts. {int((now - began) / 60)} min ", end="", flush=True)
        time.sleep(AGAIN)
    return f"The AI has not started in time ({status})."


def without_key(address):
    """What somebody without a key gets while the AI is on. It has to be 401."""
    for _ in range(6):
        status, _ = ask(address)
        if status in (200, 401, 403):
            break
        time.sleep(AGAIN)
    return status


def key_of(client):
    """The key from last time, if Modal still knows it, or a new one. Modal never shows a key again, so it is kept
    beside the sign-in, in the folder that the guide tells people to delete."""
    tokens = client.Workspace.from_context().proxy_tokens
    folder = os.path.dirname(os.environ.get("MODAL_CONFIG_PATH", ""))
    kept = os.path.join(folder, "key.txt") if folder else None
    if kept and os.path.exists(kept):
        with open(kept, encoding="ascii") as file:
            key = file.read().strip()
        if let_in(client, tokens, key):
            return key
    token = tokens.create(name="NodeDesk")
    key = f"{token.token_id}.{token.token_secret}"
    if kept:
        with open(os.open(kept, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), "w", encoding="ascii") as file:
            file.write(key)
    let_in(client, tokens, key)
    return key


def let_in(client, tokens, key):
    """Whether Modal knows the key. An account can have environments with rules of their own, and a new key opens none
    of them by itself. So it gets the one that the AI is in, and no other."""
    token = next((token for token in tokens.list() if key.startswith(token.token_id + ".")), None)
    if token and token.scoped:
        here = client.Environment.from_context().hydrate().name
        if all(other.token_id != token.token_id for other in tokens.list(environment_name=here)):
            tokens.allow(token.token_id, here)
    return token is not None


def copied(text):
    try:
        return sys.platform == "win32" and subprocess.run(["clip"], input=text.encode("ascii")).returncode == 0
    except OSError:
        return False


def main():
    here = os.path.join(os.path.dirname(os.path.abspath(__file__)), "skycua_modal.py")
    say("This puts SkyCUA on a computer that you rent at Modal. It is off when you do not use it.")
    say("While it is on, it costs about 4 US dollars an hour. Modal gives you 30 dollars a month for nothing.")
    say()
    say("1. Your account at Modal")
    if not modal("token", "info", quiet=True):
        say("   Your browser opens. Sign in there, or make an account.")
        if not modal("token", "new"):
            return "That did not work. Run this again."
    # Not earlier: it reads the sign-in only once, while it is loaded.
    import modal as client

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
    key = key_of(client)
    say("   It is there.")
    say()
    say("5. The first start. It takes longer than the later ones, which need about five minutes.")
    wrong = wait(address, key)
    say()
    if wrong:
        say("   The last words of the computer:")
        modal("app", "logs", APP, "--tail", "60")
        return f"{wrong} Run this again when it is solved. What is done already stays."
    status = without_key(address)
    if status == 200:
        modal("app", "stop", APP, "--yes")
        return "Modal let somebody in without a key, so the AI is off again. Please tell us, at github.com/berkkarabacak/nodedesk/issues."
    if status not in (401, 403):
        return f"It works, but Modal did not say that it turns away others ({status}). Run this again."
    line, place = f"{address}#{key}", "Settings, AI helper, SkyCUA"
    say("   It works, and Modal turns away everybody who has no key. It turns itself off after three minutes.")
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
