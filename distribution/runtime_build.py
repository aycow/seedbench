"""Runtime bindings in place of the development build module."""

from hashlib import sha256
from pathlib import Path
import sys

ROOT = sys.daisy_root
RENODE = sys.daisy_runtime / "renode/renode.exe"


def digest(path):
    return sha256(Path(path).read_bytes()).hexdigest()


def paths(name):
    if name not in (
        "controls",
        "filter",
        "echo",
        "diagnostic",
        "ambience",
        "passthrough",
        "biquad",
        "reverb",
        "delay",
        "half",
        "dsp",
    ):
        raise ValueError("Unknown example")
    return None, sys.daisy_runtime.parent / "resources/examples" / name


def output(*args, **kwargs):
    raise RuntimeError("Development-only symbol audit requires a source checkout")
