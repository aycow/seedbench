"""Produce independent, editable Blender files and transparent masters."""

import argparse
import shutil
import subprocess
import sys
from pathlib import Path

from layout import SPECS

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
cli = argparse.ArgumentParser()
cli.add_argument("--blender", default=shutil.which("blender"))
cli.add_argument("--samples", type=int, default=20)
cli.add_argument(
    "--proof",
    action="store_true",
    help="One sample grid per runtime pixel, independent preview directory",
)
cli.add_argument("--cpu", action="store_true")
cli.add_argument("--output", type=Path, default=ROOT / "out/m185/studio")
cli.add_argument("names", nargs="*")
a = cli.parse_args()
if not a.blender:
    bins = sorted(
        Path("C:/Program Files/Blender Foundation").glob("Blender */blender.exe")
    )
    if not bins:
        sys.exit("Blender 4.5 required for production. Specify --blender PATH.")
    a.blender = str(bins[-1])
if a.proof:
    a.output = a.output.parent / "proof"
a.output.mkdir(exist_ok=True, parents=True)
subprocess.run(
    [
        a.blender,
        "--background",
        "--factory-startup",
        "--python-exit-code",
        "1",
        "--python",
        str(HERE / "render.py"),
        "--",
        str(a.output.resolve()),
        str(a.samples),
        str(int(a.cpu)),
        "1" if a.proof else "2",
        *(a.names or SPECS),
    ],
    check=True,
)
