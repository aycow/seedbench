"""Run quick source checks or add offline Rust and prepared firmware tests."""
import argparse
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]


def run(*cmd):
    print("+", *cmd, flush=True)
    subprocess.run(cmd, cwd=ROOT, check=True, timeout=1800)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--quick", action="store_true", help="Python checks without compiled inputs")
    modes.add_argument("--without-examples", action="store_true", help="Python and ordinary Rust tests only")
    modes.add_argument("--integration", action="store_true", help="Also run prepared native integration cases")
    args = parser.parse_args()
    python = sys.executable
    os.environ["PYTHONPATH"] = str(ROOT)
    if not args.quick:
        from dev_env import configure, PYTHON
        configure()
        python = PYTHON
    run(python, "-m", "unittest", "discover", "-s", "tests", "-v")
    run(python, "distribution/test_hardening.py")
    if not args.quick:
        for crate in ("desktop-native", "timing", "study31/model"):
            run("cargo", "test", "--locked", "--offline", "--manifest-path", f"{crate}/Cargo.toml")
        if args.without_examples:
            print("Firmware-dependent checks skipped by request.")
            sys.exit(0)
        if not (ROOT / "firmware/build/passthrough.elf").is_file():
            raise SystemExit("Missing examples. See docs/development/building.md or use --without-examples.")
        for name in ("test_models", "run", "regression"):
            run(python, f"scripts/{name}.py")
        if args.integration:
            run("cargo", "test", "--locked", "--offline", "--manifest-path", "desktop-native/Cargo.toml",
                "--", "--ignored", "--test-threads=1")
