"""Build one internal-flash artifact and record its provenance."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile

from check_elf import inspect

ROOT = Path(__file__).resolve().parents[1]
LIB = ROOT / ".deps/libDaisy"
TOOLCHAIN = ROOT / ".deps/gcc-arm-none-eabi-10-2020-q4-major"
os.environ["PATH"] = str(TOOLCHAIN / "bin") + os.pathsep + os.environ["PATH"]
REV = "9498417add4a4c76bc10737d5e9f43750a4da639"
RENODE = ROOT / ".deps/renode_1.17.1-portable" / ("renode.exe" if os.name == "nt" else "renode")


def output(*args, cwd=ROOT):
    return subprocess.check_output(args, cwd=cwd, text=True).strip()


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


CONFIGS = {f"stereo-{rate}-{block}": (rate, block) for rate in (48000, 96000)
           for block in (4, 8, 16, 32, 48, 64, 128)}
BENCHMARKS = ("memory", "biquad", "delay", "dsp", "overload", *CONFIGS)


def paths(name):
    if name not in ("passthrough", "half", "controls", "adcscan", "reverb", "ambience", *BENCHMARKS):
        raise ValueError(name)
    example = name not in ("passthrough", "half")
    project = ROOT / ("benchmarks" if example else "firmware")
    unit = "dsp" if name == "overload" else name
    if name in CONFIGS:
        unit = "stereo"
    source = project / (unit + ".cpp" if example else "main.cpp")
    directory = "build" if name == "passthrough" else "build-" + name
    return source, project / directory / name


def arm_path(path, *, shorten=False):
    # The pinned GNU tools can lose non-ANSI names and overflow internal include paths.
    if os.name != "nt" or (str(path).isascii() and not shorten):
        return path
    import ctypes
    buf = ctypes.create_unicode_buffer(32768)
    length = ctypes.windll.kernel32.GetShortPathNameW(str(path), buf, len(buf))
    if 0 < length < len(buf) and buf.value.isascii() and path.samefile(buf.value):
        return Path(buf.value)
    if str(path).isascii():
        return path  # No short names on this volume. Allow short ASCII checkouts.
    raise RuntimeError("The Windows ARM toolchain requires an ASCII build path on this volume. "
                       "Use a separate ASCII checkout to build firmware. No account changes are needed.")


def make(folder, *args):
    if os.name == "nt" and not str(ROOT).isascii():
        # Make can canonicalize its initial cwd through a lossy ANSI conversion.
        # Enter the checked short name after startup and keep temporary files local.
        tmp = ROOT / "out/arm-temp"
        tmp.mkdir(parents=True, exist_ok=True)
        scratch = str(arm_path(tmp))
        env = dict(os.environ, TEMP=scratch, TMP=scratch, TMPDIR=scratch)
        env["PATH"] = str(arm_path(TOOLCHAIN / "bin")) + os.pathsep + env["PATH"]
        subprocess.run(["make", "-C", arm_path(folder), "-s", *args],
                       cwd=os.environ["SystemRoot"], env=env, check=True)
    else:
        subprocess.run(["make", "-s", *args], cwd=folder, check=True)


def build(name):
    source, base = paths(name)
    if not (LIB / ".git").exists():
        raise RuntimeError("Supply the reviewed libDaisy checkout. See docs/development/building.md")
    if not (TOOLCHAIN / "bin" / ("arm-none-eabi-gcc.exe" if os.name=="nt" else "arm-none-eabi-gcc")).is_file():
        raise RuntimeError("Pinned ARM compiler missing. Run scripts/setup.py first.")
    if os.name == "nt":
        shell = Path(shutil.which("git")).parents[1] / "usr/bin"
        if shell.exists():
            os.environ["PATH"] = str(shell) + os.pathsep + os.environ["PATH"]
        # GCC adds unnormalized multi-lib directory segments when resolving C++ headers.
        compiler_bin = arm_path(TOOLCHAIN / "bin", shorten=True)
        os.environ["PATH"] = str(compiler_bin) + os.pathsep + os.environ["PATH"]
    gcc = output("arm-none-eabi-gcc", "--version").splitlines()[0]
    if "10.2.1 20201103" not in gcc:
        raise RuntimeError("Expected Arm GNU 10-2020-q4-major")
    if output("git", "rev-parse", "HEAD", cwd=LIB) != REV or output(
            "git", "status", "--porcelain", "--untracked-files=no", cwd=LIB):
        raise RuntimeError("Expected an unmodified libDaisy v8.1.0 checkout")
    submodules = output("git", "submodule", "status", cwd=LIB).splitlines()
    if len(submodules) != 6 or any(line.lstrip().startswith(("-", "+", "U")) for line in submodules):
        raise RuntimeError("Initialize pinned libDaisy submodules")
    make(LIB, "-j4")
    make(source.parent, "TARGET=" + name, "BUILD_DIR=" + base.parent.name)
    elf = base.with_suffix(".elf").read_bytes()
    info = inspect(elf)
    binary = base.with_suffix(".bin").read_bytes()
    with tempfile.TemporaryDirectory() as temp:
        image = Path(temp) / "load.bin"
        subprocess.run(["arm-none-eabi-objcopy", "-O", "binary", arm_path(base.with_suffix(".elf")), arm_path(image.parent) / image.name],
                       check=True)
        if image.read_bytes() != binary:
            raise ValueError("Stale BIN, does not match ELF load image")
    sp, reset = struct.unpack_from("<II", binary)
    if sp != 0x20020000 or reset != int(info["entry"], 16) or len(binary) > 0x20000:
        raise ValueError("Unexpected internal flash image or vector table")
    info.update(libDaisy=REV, submodules=submodules, gcc=gcc,
                bin_sha256=digest(base.with_suffix(".bin")),
                map_sha256=digest(base.with_suffix(".map")),
                sources={f.name: digest(f) for f in [source, source.parent / "Makefile"]},
                make=output("make", "--version").splitlines()[0],
                renode=output(RENODE, "--version"), python=sys.version)
    base.with_suffix(".json").write_text(json.dumps(info, indent=2) + "\n")
    print(name, info["sha256"])


if __name__ == "__main__":
    build(sys.argv[1] if len(sys.argv) > 1 else "passthrough")

