"""SkyCUA for the helper of NodeDesk, on a computer with a large graphics card that Modal rents out by the second.

setup.ps1 puts it there. The computer starts when NodeDesk asks for it, and is off again three minutes after the last
question. Only somebody with the key gets in: Modal looks at it before anything starts.
"""
import json
import subprocess
import time
import urllib.error
import urllib.request

import modal

# The exact versions that NodeDesk was written for.
SOURCE = "41490cd327296e3fdfae4b166487cea679f2cfa6"
MODEL, REVISION = "Accio-Lab/SkyCUA-27B", "776b59b67a309a631ce18260904ab1b257b3dd58"

# The questions come in here, so it should be near you: us-east, us-west, ca-central, eu-west, ap-south, ap-southeast-2.
NEAR = "eu-west"

app = modal.App("nodedesk-skycua")
# 57 GB. Modal keeps 1 TB for nothing.
model = modal.Volume.from_name("nodedesk-skycua-model", create_if_missing=True)
# What the AI prepares when it starts for the first time. With it, the next starts are shorter.
kept = modal.Volume.from_name("nodedesk-skycua-kept", create_if_missing=True)
image = (
    modal.Image.debian_slim(python_version="3.12")
    .apt_install("git", "gcc", "g++")
    .pip_install("uv==0.14.0")
    .run_commands(
        f"git clone https://github.com/Accio-org/SkyCUA /skycua && git -C /skycua checkout {SOURCE}",
        "cd /skycua && uv pip install --system --compile-bytecode -r requirements-vllm.txt huggingface_hub",
    )
    .env({
        "TORCHINDUCTOR_CACHE_DIR": "/kept/torch", "TRITON_CACHE_DIR": "/kept/triton", "VLLM_CACHE_ROOT": "/kept/vllm",
        "XDG_CACHE_HOME": "/kept",
    })
)


@app.function(image=image, volumes={"/model": model}, cpu=4, memory=16 * 1024, timeout=2 * 60 * 60)
def fetch():
    """Gets the model and compares every file with its checksum. What is there already is not loaded again."""
    from huggingface_hub import snapshot_download

    snapshot_download(MODEL, revision=REVISION, local_dir="/model")
    subprocess.run(["python", "/skycua/tools/verify_model.py", "/model"], check=True)
    model.commit()


def state(address):
    """What SkyCUA says about itself: ok, pending or failed."""
    try:
        with urllib.request.urlopen(address + "/readyz", timeout=10) as answer:
            return json.load(answer)["status"]
    except urllib.error.HTTPError as error:
        return json.load(error)["status"]
    except OSError:
        return "pending"  # It does not listen yet.


def awake(server, address, again=2):
    """Comes back when the AI is awake, or says itself that it failed. SkyCUA listens minutes before that. If Modal then
    took it for ready, it could turn it off in the middle of a long start, because nobody gives it work yet."""
    while state(address) == "pending":
        if server.poll() is not None:
            raise RuntimeError(f"SkyCUA has ended ({server.returncode}).")
        time.sleep(again)


# crates/helper/src/skycua.rs counts with this graphics card, cpu, memory and scaledown_window. Change both together.
@app.server(
    image=image,
    volumes={"/model": model.with_mount_options(read_only=True), "/kept": kept},
    gpu="RTX-PRO-6000",
    cpu=4,
    memory=32 * 1024,
    min_containers=0,
    max_containers=1,
    scaledown_window=180,
    startup_timeout=20 * 60,
    port=8000,
    routing_region=NEAR,
)
class SkyCua:
    """Without `unauthenticated=True`, Modal lets nobody in who has no key. Keep it like that."""

    @modal.enter()
    def start(self):
        serve = ["skycua-serve", "--model", "/model", "--backend", "vllm", "--host", "0.0.0.0", "--port", "8000"]
        self.server = subprocess.Popen(serve)
        awake(self.server, "http://127.0.0.1:8000")

    @modal.exit()
    def stop(self):
        self.server.terminate()
