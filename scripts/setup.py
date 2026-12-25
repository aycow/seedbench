"""Fetch pinned public build dependencies into .deps (x86-64)."""
import os
import platform
import subprocess
import sys

from build import ROOT, RENODE, TOOLCHAIN, digest, output

DEPS = ROOT / ".deps"
WINDOWS = os.name == "nt"
ARM = "https://developer.arm.com/-/media/Files/downloads/gnu-rm/10-2020q4/"
RELEASE = "https://github.com/renode/renode/releases/download/v1.17.1/"


def fetch(url, expected, folder):
    archive = DEPS / url.split("/")[-1]
    if not archive.exists() or digest(archive) != expected:
        subprocess.run(["curl.exe" if WINDOWS else "curl", "-fsSL", "--retry", "3",
                        "-o", archive, url], check=True)
    if digest(archive) != expected:
        raise ValueError(f"SHA-256 mismatch for {archive.name}")
    marker = folder / ".archive-sha256"
    if not marker.exists() or marker.read_text() != expected:
        subprocess.run(["tar", "-xf", archive.name], cwd=DEPS, check=True)
        marker.write_text(expected)
    print(archive.name, archive.stat().st_size, expected)


def setup():
    if sys.platform not in ("linux", "win32") or platform.machine().lower() not in ("amd64", "x86_64"):
        raise RuntimeError("Setup supports Linux and Windows x86-64")
    DEPS.mkdir(exist_ok=True)
    if WINDOWS:
        fetch(RELEASE + "renode-1.17.1.windows-portable.zip",
              "226e7f984e9532847733ef3befe11063a225991e6ad7e7c1423d1f59edf2e744", RENODE.parent)
        fetch(ARM + TOOLCHAIN.name + "-win32.zip",
              "90057b8737b888c53ca5aee332f1f73c401d6d3873124d2c2906df4347ebef9e", TOOLCHAIN)
    else:
        fetch(RELEASE + "renode-1.17.1.linux-portable.tar.gz",
              "ac94177678f0ad8f76f0a95bb1b8ad666b448d9a71545b1a06c80b3a847f8d9c", RENODE.parent)
        fetch(ARM + TOOLCHAIN.name + "-x86_64-linux.tar.bz2",
              "21134caa478bbf5352e239fbc6e2da3038f8d2207e089efc96c3b55f1edcd618", TOOLCHAIN)
    print(output(RENODE, "--version"))
    print(output(TOOLCHAIN / "bin" / ("arm-none-eabi-gcc.exe" if WINDOWS else "arm-none-eabi-gcc"), "--version").splitlines()[0])


if __name__ == "__main__":
    setup()
