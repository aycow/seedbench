"""Rebuild the freestanding SeedBench demos using the pinned developer Arm compiler."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
DEFAULT = ROOT / ".deps/gcc-arm-none-eabi-10-2020-q4-major/bin"
OUT = ROOT / "out/windows/demos"
NAMES = ("controls", "filter", "echo", "passthrough", "diagnostic")
SOURCES = ("demo.cpp", "start.S", "layout.ld")


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def build(dest, tools):
    dest.mkdir(parents=True, exist_ok=True)
    runtime = dest / "runtime"
    runtime.mkdir(exist_ok=True)
    suffix = ".exe" if os.name == "nt" else ""
    flags = ["-mcpu=cortex-m7", "-mthumb", "-mfpu=fpv5-d16", "-mfloat-abi=hard"]
    records = {}
    with tempfile.TemporaryDirectory(dir=dest) as scratch:
        stage = Path(scratch)
        for s in SOURCES:
            shutil.copyfile(HERE/s, stage/s)

        def run(tool, *args):
            exe = tools/("arm-none-eabi-" + tool + suffix)
            return subprocess.check_output([exe, *args], cwd=stage, text=True)

        version = run("g++", "--version").splitlines()[0]
        if "10.2.1 20201103" not in version:
            raise RuntimeError("Use the Arm GNU 10-2020-q4-major compiler from SeedBench setup.")
        run("gcc", *flags, "-c", "start.S", "-o", "start.o")
        for name in NAMES:
            run("g++", *flags, "-Os", "-std=c++14", "-ffreestanding", "-fno-builtin",
                "-fno-exceptions", "-fno-rtti", "-fno-unwind-tables", "-fno-ipa-cp",
                "-fno-asynchronous-unwind-tables", "-nostdinc", "-nostdinc++",
                "-ffunction-sections", "-fdata-sections", "-D"+name.upper(),
                "-c", "demo.cpp", "-o", "demo.o")
            run("g++", *flags, "-nostdlib", "-static", "-Wl,--build-id=none,--gc-sections",
                "-Wl,-Map=demo.map", "-T", "layout.ld", "start.o", "demo.o", "-o", "demo.elf")
            run("objcopy", "-O", "binary", "demo.elf", "demo.bin")
            elf = stage/"demo.elf"
            flash = (stage/"demo.bin").read_bytes()
            vector, reset = struct.unpack_from("<II", flash)
            if (vector != 0x20020000 or reset != struct.unpack_from("<I", elf.read_bytes(), 24)[0]
                    or len(flash) > 131072 or run("nm", "--undefined-only", "demo.elf").strip()):
                raise ValueError("Unexpected entry, flash size or unresolved dependency")
            entries = [line.split()[1] for line in (stage/"demo.map").read_text().splitlines()
                       if line.startswith("LOAD ") and line.strip() != "LOAD linker stubs"]
            if entries != ["start.o", "demo.o"]:
                raise ValueError(f"Unexpected link inputs {entries}")
            record = dict(name=name, sha256=digest(elf), originalHash=digest(elf),
                          flash=digest(stage/"demo.bin"), flashBytes=len(flash), compiler=version,
                          license="Apache-2.0", objects=entries,
                          sources={s: digest(stage/s) for s in SOURCES})
            (runtime/(name+".json")).write_text(json.dumps(record, indent=2)+"\n", encoding="utf-8")
            shutil.copyfile(elf, runtime/(name+".elf"))
            (dest/(name+".symbols")).write_text(run("nm", "-C", "-S", "demo.elf"))
            (dest/(name+".sections")).write_text(run("readelf", "-W", "-a", "demo.elf"))
            for ext in (".map", ".bin"):
                shutil.copyfile(stage/("demo"+ext), dest/(name+ext))
            records[name] = record
            print(name, record["sha256"], len(flash), "flash bytes")
    return records


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tools", type=Path, default=DEFAULT)
    parser.add_argument("--out", type=Path, default=OUT)
    args = parser.parse_args()
    build(args.out.resolve(), args.tools.resolve())


