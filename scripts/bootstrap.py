"""Acquire Windows source dependencies. Never fetch firmware middleware or installer inputs."""
import argparse
import json
import os
import platform
import shutil
import subprocess
import sys
import venv
from pathlib import Path

from dev_env import ROOT, VENV, PYTHON, WHEELS, configure


def run(*args):
    print("+", *args, flush=True)
    try:
        subprocess.run(args, cwd=ROOT, check=True)
    except subprocess.CalledProcessError as exc:
        raise SystemExit(
            f"Step failed ({exc.returncode}): {args[0]} {args[1]}. "
            "See the error above and docs/development/building.md. "
            "For a download error check network access, proxy and trusted certificates."
        ) from exc


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--examples", action="store_true",
                        help="Compile all examples using an existing, authorized .deps/libDaisy checkout")
    args = parser.parse_args()
    configure(prepared=False)
    required = ["git", "make", "cargo", "rustc", "curl.exe", "tar.exe"]
    missing = [tool for tool in required if not shutil.which(tool)]
    if missing:
        raise SystemExit("Add to PATH before bootstrap: " + ", ".join(missing))
    if not list(Path(os.environ["ProgramFiles(x86)"]).glob("Windows Kits/10/bin/*/x64/rc.exe")):
        raise SystemExit("Install the Windows SDK resource compiler with MSVC Desktop C++ tools.")
    if platform.machine().lower() not in ("amd64", "x86_64"):
        raise SystemExit("Use an x64 Windows host.")
    rust = subprocess.check_output(["rustc", "-Vv"], text=True)
    if "host: x86_64-pc-windows-msvc" not in rust:
        raise SystemExit("Select the x86_64-pc-windows-msvc Rust toolchain.")
    print(rust)
    if args.examples and not (ROOT / ".deps/libDaisy/.git").exists():
        raise SystemExit("Supply the reviewed libDaisy checkout first. See docs/development/building.md.")
    run("make", "--version")
    run(sys.executable, "-B", "scripts/setup.py")
    venv.create(VENV, with_pip=False)
    capstone = "capstone-5.0.6-py3-none-win_amd64.whl"
    pin = json.loads((ROOT / "distribution/pins.json").read_bytes())[capstone]
    # The interpreter in the project venv consumes these wheels without global site packages.
    run(sys.executable, "-I", "-m", "pip", "--isolated", "--disable-pip-version-check",
        "install", "--only-binary=:all:", "--no-cache-dir", "--ignore-installed",
        "--upgrade", "--require-hashes", "--target", WHEELS,
        "-r", "distribution/requirements-win64.txt", pin["url"] + "#sha256=" + pin["sha256"])
    run(PYTHON, "-B", "-c", "import capstone,jsonschema,numpy,pefile,psutil")
    for crate in ("desktop-native", "timing", "study31/model"):
        run("cargo", "fetch", "--locked", "--target", "x86_64-pc-windows-msvc",
            "--manifest-path", f"{crate}/Cargo.toml")
    if args.examples:
        from package import EXAMPLES
        for name in EXAMPLES:
            run(PYTHON, "-B", "scripts/build.py", name)
    else:
        print("Example build skipped. See docs/development/building.md for the manual SDK prerequisite.")
    print("Source tools ready. Next: python scripts/desktop.py build")


if __name__ == "__main__":
    main()
