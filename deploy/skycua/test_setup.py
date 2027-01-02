"""Tries setup.py with the real client of Modal, a pretended Modal and a pretended SkyCUA. It costs nothing:

    python -m pip install modal==1.7.1
    python deploy/skycua/test_setup.py

Every run of the setup is a process of its own, because the client reads the sign-in only once. At the beginning there is
no sign-in, and it appears while the setup runs, as it does for people.
"""
import asyncio
import json
import os
import socket
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import grpclib.server
from google.protobuf.empty_pb2 import Empty
from modal_proto import api_pb2
from modal_proto.api_grpc import ModalClientBase

import skycua_modal

HERE = os.path.dirname(os.path.abspath(__file__))

# What the setup would start as programs: it signs in, and everything else just works.
RUN = """
import os, sys
sys.path.insert(0, sys.argv[1])
import setup
def modal(*what, quiet=False):
    print("[modal]", *(os.path.basename(one) for one in what), flush=True)
    path = os.environ["MODAL_CONFIG_PATH"]
    if what == ("token", "info"):
        return os.path.exists(path)
    if what == ("token", "new"):
        with open(os.open(path, os.O_WRONLY | os.O_CREAT, 0o600), "w") as file:
            file.write('[ann]\\ntoken_id = "ak-test"\\ntoken_secret = "as-test"\\nactive = true\\n')
    return True
setup.modal, setup.AGAIN, setup.KNOWN, setup.PATIENCE = modal, 0.05, 1, 8
setup.webbrowser.open = lambda address: print("[browser]", address)
setup.copied = lambda text: False
sys.exit(setup.main())
"""


class Modal(ModalClientBase):
    """Answers the few questions that the client asks here. Every other one is an error."""

    def __init__(self):
        self.tokens, self.address, self.asked = [], "", set()
        # With rules for environments, a new key opens nothing until it is allowed somewhere.
        self.rules, self.allowed = False, []
        loop = asyncio.new_event_loop()
        threading.Thread(target=loop.run_forever, daemon=True).start()
        self.url = asyncio.run_coroutine_threadsafe(self.open(), loop).result()

    async def open(self):
        with socket.create_server(("127.0.0.1", 0)) as free:
            port = free.getsockname()[1]
        self.server = grpclib.server.Server([self])
        await self.server.start("127.0.0.1", port)
        return f"http://127.0.0.1:{port}"

    async def ClientHello(self, stream):
        await self.answer(stream, api_pb2.ClientHelloResponse())

    async def AuthTokenGet(self, stream):
        await self.answer(stream, api_pb2.AuthTokenGetResponse(token="a.e30.b"))

    async def FunctionGet(self, stream):
        about = api_pb2.FunctionHandleMetadata(function_name="SkyCua", _experimental_flash_urls=[self.address + "/"])
        found = api_pb2.FunctionData(ranked_functions=[{"rank": 0}])
        found = api_pb2.FunctionGetResponse(function_id="fu-1", handle_metadata=about, function=found)
        asked = await self.answer(stream, found)
        assert (asked.app_name, asked.object_tag) == ("nodedesk-skycua", "SkyCua"), asked

    async def WorkspaceNameLookup(self, stream):
        await self.answer(stream, api_pb2.WorkspaceNameLookupResponse(username="ann"))

    async def WebhookTokenList(self, stream):
        await self.answer(stream, api_pb2.WebhookTokenListResponse(tokens=self.tokens))

    async def WebhookTokenCreate(self, stream):
        number = len(self.tokens) + 1
        await self.answer(stream, api_pb2.TokenCreateResponse(token_id=f"wk-{number}", token_secret=f"ws-{number}"))
        self.tokens.append({"token_id": f"wk-{number}", "name": "NodeDesk", "scoped": self.rules})

    async def EnvironmentGetOrCreate(self, stream):
        about = api_pb2.EnvironmentMetadata(name="main")
        await self.answer(stream, api_pb2.EnvironmentGetOrCreateResponse(environment_id="en-1", metadata=about))

    async def WebhookTokenListForEnvironment(self, stream):
        there = [token for token in self.tokens if token["token_id"] in self.allowed]
        asked = await self.answer(stream, api_pb2.WebhookTokenListResponse(tokens=there))
        assert asked.environment_name == "main", asked

    async def WebhookTokenEnvironmentAdd(self, stream):
        asked = await self.answer(stream, Empty())
        assert asked.environment_id == "en-1", asked
        self.allowed.append(asked.token_id)

    def opens(self, key):
        return not self.rules or key.removeprefix("Bearer ").split(".")[0] in self.allowed

    async def answer(self, stream, reply):
        self.asked.add(stream.metadata.get("x-modal-token-id"))
        asked = await stream.recv_message()
        await stream.send_message(reply)
        return asked


Modal.__abstractmethods__ = frozenset()


class SkyCua:
    """Modal's door and SkyCUA behind it. `story` is what somebody with the key gets, one after the other. Without a
    door, everybody gets it."""

    def __init__(self, story, without=None, opens=lambda key: True):
        self.keys = []
        story = list(story)
        outer = self

        class Door(BaseHTTPRequestHandler):
            def log_message(self, *_):
                pass

            def do_GET(self):
                key = self.headers.get("Authorization")
                outer.keys.append(key)
                if without and not (key and opens(key)):
                    status, body = without, ""
                else:
                    status, body = story.pop(0) if len(story) > 1 else story[0]
                body = body.encode()
                self.send_response(status)
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Door)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.address = f"http://127.0.0.1:{self.server.server_port}"


ASLEEP = (503, "no container")
STARTS = (503, json.dumps({"ready": False, "status": "pending"}))
FAILED = (503, json.dumps({"ready": False, "status": "failed"}))
AWAKE = (200, json.dumps({"ready": True, "status": "ok"}))
UNKNOWN = (401, "")


class Setup(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.addCleanup(self.folder.cleanup)
        self.modal = Modal()

    def run_it(self, story, without=401):
        sky = SkyCua(story, without, self.modal.opens)
        self.modal.address = sky.address
        about = {name: text for name, text in os.environ.items() if not name.startswith("MODAL_") and "proxy" not in name.lower()}
        about |= {"MODAL_CONFIG_PATH": os.path.join(self.folder.name, "modal.toml"), "MODAL_SERVER_URL": self.modal.url, "PYTHONUTF8": "1"}
        done = subprocess.run([sys.executable, "-c", RUN, HERE], input="\n", capture_output=True, text=True, env=about, timeout=60)
        if "Traceback" in done.stderr:
            self.fail(done.stdout + done.stderr)
        return done.returncode, done.stdout + done.stderr, sky

    def test_it_notices_a_sign_in_that_was_not_there_at_the_beginning(self):
        code, said, sky = self.run_it([ASLEEP, ASLEEP, STARTS, AWAKE])
        self.assertEqual(code, 0, said)
        self.assertIn("[modal] token new", said)
        self.assertIn(f"\n{sky.address}#wk-1.ws-1\n", said)
        self.assertEqual(sky.keys, ["Bearer wk-1.ws-1"] * 4 + [None])
        self.assertEqual(self.modal.asked, {"ak-test"})

    def test_it_can_run_again_and_the_key_stays(self):
        code, _, _ = self.run_it([FAILED])
        self.assertEqual(code, 1)
        code, said, _ = self.run_it([AWAKE])
        self.assertEqual(code, 0, said)
        self.assertNotIn("[modal] token new", said)
        self.assertIn("#wk-1.ws-1\n", said)
        # Somebody deleted it at Modal.
        self.modal.tokens[:] = [{"token_id": "wk-10", "name": "other"}]
        code, said, _ = self.run_it([AWAKE])
        self.assertIn("#wk-2.ws-2\n", said)

    def test_a_new_key_may_need_a_moment(self):
        code, said, _ = self.run_it([UNKNOWN, UNKNOWN, ASLEEP, AWAKE])
        self.assertEqual(code, 0, said)
        began = time.monotonic()
        code, said, _ = self.run_it([UNKNOWN])
        self.assertEqual(code, 1)
        self.assertIn("Modal does not take the new key (401).", said)
        self.assertLess(time.monotonic() - began, 20)

    def test_a_new_key_opens_the_environment_of_the_ai(self):
        self.modal.rules = True
        code, said, _ = self.run_it([AWAKE])
        self.assertEqual(code, 0, said)
        self.assertEqual(self.modal.allowed, ["wk-1"])
        code, said, _ = self.run_it([AWAKE])
        self.assertEqual((code, self.modal.allowed), (0, ["wk-1"]), said)
        # A setup that did not know this left a key that opens nothing.
        self.modal.allowed.clear()
        code, said, _ = self.run_it([AWAKE])
        self.assertEqual((code, self.modal.allowed), (0, ["wk-1"]), said)
        self.assertIn("#wk-1.ws-1\n", said)

    def test_a_start_that_fails_shows_why(self):
        code, said, _ = self.run_it([STARTS, FAILED])
        self.assertEqual(code, 1)
        self.assertIn("[modal] app logs nodedesk-skycua --tail 60", said)
        self.assertIn("The AI did not start.", said)
        self.assertNotIn("#wk-", said)

    def test_nobody_gets_in_without_a_key(self):
        code, said, _ = self.run_it([AWAKE], without=200)
        self.assertEqual(code, 1)
        self.assertIn("[modal] app stop nodedesk-skycua --yes", said)
        self.assertNotIn("#wk-", said)
        # It was busy and said nothing about the key, so the AI stays where it is.
        code, said, _ = self.run_it([AWAKE], without=503)
        self.assertEqual(code, 1)
        self.assertNotIn("app stop", said)


class Start(unittest.TestCase):
    """What the rented computer does before Modal may take it for ready."""

    def start(self, story, program="import time; time.sleep(20)"):
        sky = SkyCua(story)
        server = subprocess.Popen([sys.executable, "-c", program])
        self.addCleanup(server.wait)
        self.addCleanup(server.kill)
        skycua_modal.awake(server, sky.address, again=0.02)
        return len(sky.keys)

    def test_it_waits_until_the_ai_is_awake_or_says_that_it_failed(self):
        self.assertEqual(self.start([STARTS, STARTS, AWAKE]), 3)
        self.assertEqual(self.start([STARTS, FAILED]), 2)

    def test_it_notices_an_ai_that_ends(self):
        with self.assertRaisesRegex(RuntimeError, "ended .3"):
            self.start([STARTS], "raise SystemExit(3)")


if __name__ == "__main__":
    unittest.main()
