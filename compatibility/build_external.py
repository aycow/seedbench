"""Build clean upstream Make targets outside this checkout. Only explicit keys."""

import argparse
import hashlib
import json
import shutil
import subprocess as sp
from catalog import ROOT, OUT, LAB, REPOS, LIB, DSP, CASES, VARIANTS, image, os, Path


def call(*args, cwd=LAB):
    return sp.check_output(args, cwd=cwd, text=True).strip()


def prepare():
    LAB.mkdir(parents=True, exist_ok=True)
    for name, (repo, rev) in REPOS.items():
        d = LAB / name
        if not d.exists():
            sp.run(["git", "init", "-q", str(d)], check=True)
            call("git", "remote", "add", "origin", "https://github.com/" + repo, cwd=d)
            call("git", "fetch", "--depth", "1", "origin", rev, cwd=d)
            call("git", "checkout", "--detach", rev, cwd=d)
        verify(name)
        if name in ("DaisyExamples", "FunBox") or name.startswith("v"):
            cmd = [
                "git",
                "submodule",
                "update",
                "--init",
                "--recursive",
                "--depth",
                "1",
            ]
            if name in ("DaisyExamples", "FunBox"):
                cmd.extend(["DaisySP", "libDaisy"])
            sp.run(cmd, cwd=d, check=True)
    for name in (
        LIB,
        DSP,
        "vintage",
        "FunBox/libDaisy",
        "FunBox/DaisySP",
        "v5.4.0",
        "v7.1.0",
    ):
        sp.run(["make", "-s", "-j6"], cwd=LAB / name, check=True)


def verify(name):
    d = LAB / name
    if call("git", "rev-parse", "HEAD", cwd=d) != REPOS[name][1] or call(
        "git", "status", "--porcelain", "--untracked-files=no", cwd=d
    ):
        raise RuntimeError("Expected pinned unmodified checkout: " + name)


def build(key):
    base = VARIANTS.get(key, key)
    folder = LAB / CASES[base]
    target = image(key)
    target.parent.mkdir(exist_ok=True, parents=True)
    record = target.with_name("build.json")
    suffix = key[len(base) + 1 :]
    lib = suffix if suffix.startswith("v") else LIB
    dsp = DSP
    if suffix == "pinned":
        lib, dsp = "FunBox/libDaisy", "FunBox/DaisySP"
    options = ["BUILD_DIR=build-m19-" + key]
    for dep, name in [(lib, "LIBDAISY_DIR"), (dsp, "DAISYSP_DIR")]:
        options.append(
            name + "=" + os.path.relpath(LAB / dep, folder).replace(chr(92), "/")
        )
    if suffix.startswith("O"):
        options.append("OPT=-" + suffix)
    mode = {"E02": "QSPI", "E03": "SRAM"}.get(key, suffix.upper())
    if mode in ("SRAM", "QSPI"):
        options.append("APP_TYPE=BOOT_" + mode)
    cmd = ["make", "-s", "-j3", *options]
    meta = dict(
        case=base,
        source=CASES[base],
        lib=call("git", "rev-parse", "HEAD", cwd=LAB / lib),
        dsp=call("git", "rev-parse", "HEAD", cwd=LAB / dsp),
        gcc=call("arm-none-eabi-gcc", "--version").splitlines()[0],
        args=cmd,
        status="BUILD_BLOCKED",
    )
    target.unlink(missing_ok=True)
    with (target.parent / "build.log").open("w") as log:
        env = os.environ.copy()
        if suffix == "includes":
            meta["CPLUS_INCLUDE_PATH"] = DSP + "/Source/Utility"
            env["CPLUS_INCLUDE_PATH"] = str(LAB / meta["CPLUS_INCLUDE_PATH"])
        status = sp.run(
            cmd, cwd=folder, stdout=log, stderr=sp.STDOUT, env=env
        ).returncode
    if not status:
        [elf] = (folder / ("build-m19-" + key)).glob("*.elf")
        if suffix in ("nodebug", "stripped"):
            flag = "--strip-all" if suffix == "stripped" else "--strip-debug"
            sp.run(["arm-none-eabi-strip", flag, "-o", target, elf], check=True)
            meta["strip"] = flag
        else:
            shutil.copyfile(elf, target)
        meta.update(
            status="built",
            elf=elf.name,
            sha256=hashlib.sha256(target.read_bytes()).hexdigest(),
        )
    record.write_text(json.dumps(meta, indent=2))
    print(key, meta["status"], flush=True)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--prepare", action="store_true")
    cli.add_argument("keys", nargs="*")
    args = cli.parse_args()
    if LAB.is_relative_to(ROOT):
        raise ValueError("Choose an external build root")
    tool = ROOT / ".deps/gcc-arm-none-eabi-10-2020-q4-major/bin"
    os.environ["PATH"] = str(tool) + os.pathsep + os.environ["PATH"]
    if os.name == "nt":
        os.environ["PATH"] = (
            str(Path(shutil.which("git")).parents[1] / "usr/bin")
            + os.pathsep
            + os.environ["PATH"]
        )
    if args.prepare:
        prepare()
    keys = args.keys or [*CASES, *VARIANTS]
    for name in REPOS:
        verify(name)
    for key in keys:
        build(key)
