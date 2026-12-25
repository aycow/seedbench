"""Isolate contributor dependencies while retaining the documented build tools."""
from pathlib import Path
import os
import sys

ROOT = Path(__file__).resolve().parents[1]
DEPS = ROOT / ".deps"
WHEELS = DEPS / "m20/verify"
VENV = DEPS / "dev-python"
PYTHON = VENV / "Scripts/python.exe"


def configure(*, prepared=True):
    if os.name != "nt" or sys.version_info[:2] != (3, 14) or sys.maxsize < 2**32:
        raise SystemExit("Use CPython 3.14 x64 on Windows for the developer build.")
    if not __debug__:
        raise SystemExit("Use a Python interpreter with assertions enabled.")
    if prepared and not PYTHON.is_file():
        raise SystemExit("Run python scripts/bootstrap.py before building or starting the desktop.")
    for key in ("PYTHONHOME", "PYTHONUSERBASE", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER"):
        os.environ.pop(key, None)
    os.environ.update(CARGO_HOME=str(DEPS / "cargo"), CARGO_TARGET_DIR=str(ROOT / "out/cargo"),
                      PYTHONNOUSERSITE="1", PYTHONUTF8="1", PIP_NO_CACHE_DIR="1",
                      PYTHONPATH=os.pathsep.join(map(str, (WHEELS, ROOT))))
    if prepared:
        os.environ["PATH"] = str(PYTHON.parent) + os.pathsep + os.environ["PATH"]
        os.environ["CARGO_NET_OFFLINE"] = "true"
    os.environ.setdefault("CARGO_BUILD_JOBS", "4")
