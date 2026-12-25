"""Run the headless CI sequence locally."""
import subprocess
import sys

from build import ROOT


def main():
    for args in [
        ["-m", "unittest", "discover", "-s", "tests", "-v"],
        ["scripts/build.py"],
        ["scripts/build.py", "half"],
        ["scripts/test_models.py"],
        ["scripts/run.py"],
        ["scripts/regression.py"],
    ]:
        print("python", *args, flush=True)
        subprocess.run([sys.executable, "-u", *args], cwd=ROOT, timeout=600, check=True)


if __name__ == "__main__":
    main()
