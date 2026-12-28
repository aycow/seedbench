"""Stage and verify the Windows online installer. See docs/development/building.md."""
# SPDX-License-Identifier: Apache-2.0
from pathlib import Path
import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import zipfile

import artifacts

DIST = Path(__file__).resolve().parent
ROOT = DIST.parent
CACHE = ROOT / ".deps/m20"
VERSION = "0.1.0-alpha.2"
EXAMPLES = ("controls", "diagnostic", "echo", "filter", "passthrough")
LAYOUT = json.loads((DIST / "layout.json").read_bytes())


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def files(folder):
    return sorted(f for f in folder.rglob("*") if f.is_file())


def put(src, dest):
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src, dest)


def write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes((json.dumps(data, sort_keys=True, indent=1) + "\n").encode())


def inputs(fetch=False):
    nsis = json.loads((DIST / "pins.json").read_bytes())["nsis-3.13.zip"]
    pins = dict(LAYOUT["archives"])
    pins["nsis-3.13.zip"] = (nsis["url"], None, nsis["sha256"])
    for name, (url, _, expected) in pins.items():
        path = CACHE / name
        if fetch and not path.exists():
            CACHE.mkdir(parents=True, exist_ok=True)
            subprocess.run(["curl.exe", "-fsSL", "--proto", "=https", "--retry", "3",
                            url, "-o", path], check=True)
        if digest(path) != expected:
            raise ValueError(name)


def stage():
    inputs()
    sys.path.extend([str(ROOT / "scripts"), str(ROOT)])
    from desktop_host import stimulus, seed2

    PAYLOAD.mkdir(parents=True)
    runtime = PAYLOAD / "runtime"
    for name in LAYOUT["archives"]:
        with zipfile.ZipFile(CACHE / name) as z:
            for target, (archive, member) in LAYOUT["members"].items():
                if name == archive:
                    dest = PAYLOAD / target
                    if not dest.resolve().is_relative_to(runtime):
                        raise ValueError(target)
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    dest.write_bytes(z.read(member))
    for rel in LAYOUT["sources"]:
        src = Path(*Path(rel).parts[2:])
        if src.as_posix() == "scripts/build.py":
            src = Path("distribution/runtime_build.py")
        put(ROOT / src, PAYLOAD / rel)
    put(DIST / "launch.py", runtime / "launch.py")
    for f in files(DIST / "windows"):
        put(f, PAYLOAD / f.relative_to(DIST / "windows"))
    put(ROOT / "THIRD_PARTY_NOTICES.md", PAYLOAD / "licenses/THIRD_PARTY_NOTICES.md")
    for name in ("demo.cpp", "start.S", "layout.ld", "build.py", "verify.py", "README.md"):
        put(ROOT / "examples/minimal" / name, PAYLOAD / "licenses/minimal" / name)
    for name in EXAMPLES:
        for ext in (".elf", ".json"):
            put(ROOT / "out/windows/demos/runtime" / (name + ext),
                PAYLOAD / "resources/examples" / (name + ext))
    write(PAYLOAD / "resources/board.json", dict(pads=seed2.PADS, ports=seed2.PORTS,
                                                analog=seed2.ANALOG, channels=seed2.CHANNELS))
    (PAYLOAD / "resources/demo.pcm").write_bytes(stimulus())
    native = ROOT / "out/gnu/x86_64-pc-windows-gnu/release"
    put(native / "SeedBench.exe", PAYLOAD / "SeedBench.exe")
    put(native / "SeedTiming.exe", runtime / "SeedTiming.exe")
    put(native / "seed31.exe", runtime / "SeedTiming-M30.exe")
    put(ROOT / "out/windows/SeedAudio33.dll", runtime / "SeedAudio33.dll")
    index = runtime / "runtime-files.json"
    write(index, dict(schema=1, version=VERSION, sha256={
        f.relative_to(runtime).as_posix(): digest(f) for f in files(runtime)
    }))
    write(PAYLOAD / "version.json", dict(
        version=VERSION, platform="windows-x64", release="Unsigned developer alpha",
        python="3.14.0", renode="1.17.1", runtime_sha256=digest(index),
        timing=dict(worker="runtime/backend/timing/session.py", executable="runtime/SeedTiming.exe",
                    sha256=digest(runtime / "SeedTiming.exe"), capstone="5.0.6",
                    m30="SeedTiming-M30.exe", m30_sha256=digest(runtime / "SeedTiming-M30.exe"))))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("action", choices=["prepare", "stage", "installer", "verify", "all"])
    cli.add_argument("--out", type=Path, default=ROOT / "out/windows/release")
    args = cli.parse_args()
    OUT = args.out.resolve()
    WORK = OUT / "setup"
    PAYLOAD = OUT / "application"
    SETUP = OUT / f"SeedBench-{VERSION}-Setup-x64.exe"
    if not OUT.is_relative_to(ROOT / "out") or os.getenv("DAISY_SETUP_VERSION"):
        raise ValueError("Use an isolated output directory under out/ and the source version")
    if args.action in ("all", "prepare"):
        inputs(fetch=True)
    if args.action in ("all", "stage"):
        stage()
    if args.action in ("all", "installer"):
        WORK.mkdir(parents=True)
        if SETUP.exists():
            raise FileExistsError(SETUP)
        artifacts.installer(sys.modules[__name__])
    if args.action in ("all", "verify"):
        artifacts.verify(sys.modules[__name__])
