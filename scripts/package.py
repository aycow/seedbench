"""Build a local, unsigned, offline Windows evaluation bundle."""

import argparse, csv, hashlib, json, os, platform, shutil, subprocess as sp, sys, tempfile, time, zipfile
from pathlib import Path
from datetime import datetime, timezone
from build import arm_path, ROOT, RENODE, TOOLCHAIN, paths, digest, REV

DIST = ROOT / "distribution"
OUT = ROOT / "out/seedbench"
WORK = OUT / "pack"
CACHE = ROOT / ".deps/m20"
RELEASE = OUT / "release"
PAYLOAD = WORK / "SeedBench"
ZIP = RELEASE / "SeedBench-0.1.0-alpha.1-Portable-x64.zip"
SETUP = RELEASE / "SeedBench-0.1.0-alpha.1-Setup-x64.exe"
VERSION = "0.1.0-alpha.1"
EXAMPLES = "controls ambience passthrough half delay reverb biquad dsp".split()
sys.path.insert(0, str(DIST))


def write(p, d):
    p.parent.mkdir(exist_ok=True, parents=True)
    p.write_text(json.dumps(d, indent=2, ensure_ascii=True) + "\n", encoding="utf-8")


def put(p, q):
    q.parent.mkdir(exist_ok=True, parents=True)
    shutil.copyfile(p, q)


def files(p):
    return sorted(f for f in p.rglob("*") if f.is_file())


def clean():
    if PAYLOAD.exists():
        if (
            PAYLOAD.resolve() != ROOT / "out/seedbench/pack/SeedBench"
            or not (PAYLOAD / ".owned").is_file()
            and not (PAYLOAD / "version.json").is_file()
        ):
            raise RuntimeError("Unrecognized staging area")
        shutil.rmtree(PAYLOAD)


def prepare():
    CACHE.mkdir(exist_ok=True, parents=True)
    for name, record in json.loads((DIST / "pins.json").read_bytes()).items():
        p = CACHE / name
        if not p.exists():
            sp.run(
                ["curl.exe", "-fsSL", "--retry", "3", record["url"], "-o", p],
                check=True,
            )
        if digest(p) != record["sha256"]:
            raise ValueError("Bad dependency hash " + name)
    for name, expected in [
        (
            "renode-1.17.1.windows-portable.zip",
            "226e7f984e9532847733ef3befe11063a225991e6ad7e7c1423d1f59edf2e744",
        ),
        (
            TOOLCHAIN.name + "-win32.zip",
            "90057b8737b888c53ca5aee332f1f73c401d6d3873124d2c2906df4347ebef9e",
        ),
    ]:
        if digest(ROOT / ".deps" / name) != expected:
            raise ValueError(name)


def native(*, bundled=False):
    destination = WORK / "native" if bundled else OUT
    env = os.environ.copy()
    rc = sorted(
        Path(os.environ["ProgramFiles(x86)"]).glob("Windows Kits/10/bin/*/x64/rc.exe")
    )[-1]
    target = Path(env.get("CARGO_TARGET_DIR", ROOT / "desktop-native/target")).resolve()
    env.update(
        CARGO_ENCODED_RUSTFLAGS=f"--remap-path-prefix={Path.home()}=local",
        DAISY_RC=str(rc),
        CARGO_TARGET_DIR=str(target),
    )
    sp.run(
        [
            "cargo",
            "build",
            "--locked",
            "--release",
            "--manifest-path",
            "desktop-native/Cargo.toml",
            *(["--features", "bundled"] if bundled else []),
        ],
        env=env,
        check=True,
    )
    put(target / "release/SeedBench.exe", destination / "SeedBench.exe")

    sp.run(
        ["cargo", "build", "--locked", "--release", "--manifest-path", "timing/Cargo.toml"],
        env=env, check=True,
    )
    put(target / "release/SeedTiming.exe", destination / "SeedTiming.exe")
    if not bundled:
        sp.run(["cargo", "build", "--locked", "--release", "--manifest-path",
                "study31/model/Cargo.toml"], env=env, check=True)
        put(target / "release/seed31.exe", destination / "SeedTiming-M30.exe")
        sp.run(["powershell.exe", "-NoProfile", "-NonInteractive", "-File",
                str(ROOT / "native33/build.ps1")], cwd=ROOT, check=True)


def stage():
    prepare()
    clean()
    PAYLOAD.mkdir()
    (PAYLOAD / ".owned").touch()
    put(WORK / "native/SeedBench.exe", PAYLOAD / "SeedBench.exe")
    runtime = PAYLOAD / "runtime"
    # Keep the managed component graph intact, including the SDK assemblies
    # used by the Roslyn monitor. Limit tlib to ARM-M little endian.
    with zipfile.ZipFile(ROOT / ".deps/renode-1.17.1.windows-portable.zip") as archive:
        for entry in archive.infolist():
            if entry.is_dir():
                continue
            path = Path(*Path(entry.filename).parts[1:])
            if path.as_posix() != "scripts/monitor.py" and (
                not path.parts
                or path.parts[0] in ("platforms", "scripts", "tools", "tests")
            ):
                continue
            if path.name in ("renode-test.bat", "index.html"):
                continue
            if path.parts[0] == "platform-lib" and path.name not in (
                "translate-arm-m-le.so",
                "libllvm-disas.so",
            ):
                continue
            target = runtime / "renode" / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(archive.read(entry))
    assert (runtime / "renode/renode.exe").exists()
    with zipfile.ZipFile(CACHE / "python.zip") as z:
        z.extractall(runtime / "python")
    # Each MSVC executable resolves the CRT from its own directory. Never
    # depend on an existing machine-wide Visual C++ installation.
    for folder in (PAYLOAD, runtime):
        put(runtime / "python/vcruntime140.dll", folder / "vcruntime140.dll")
    for tool in ("c++filt", "objdump"):
        name = "arm-none-eabi-" + tool + ".exe"
        put(TOOLCHAIN / "bin" / name, runtime / "binutils" / name)
    put(WORK / "native/SeedTiming.exe", runtime / "SeedTiming.exe")
    for name in json.loads((DIST / "pins.json").read_bytes()):
        if not name.endswith(".whl"):
            continue
        package = name.split("-")[0]
        with zipfile.ZipFile(CACHE / name) as wheel:
            for member in wheel.namelist():
                if member.startswith(package + "/") and member.endswith((".dll", ".py", ".pyd")):
                    if not member.startswith((package + "/tests/", package + "/test/")):
                        wheel.extract(member, runtime / "vendor")
                if ".dist-info/" in member and member.endswith(("/LICENSE.TXT", "/LICENSE")):
                    dest = PAYLOAD / "licenses" / (package + ".txt")
                    dest.parent.mkdir(exist_ok=True)
                    dest.write_bytes(wheel.read(member))
    put(DIST / "launch.py", runtime / "launch.py")
    put(DIST / "runtime_build.py", runtime / "backend/scripts/build.py")
    for folder, names in {
        "timing": "session acquire pack",
        "scripts": "run check_elf profile_firmware desktop_host",
        "profiling": "cpu memory trace monitors performance",
        "live": "engine controller",
        "hardware": "board session seed2 startup",
        "audio": "wavcheck",
    }.items():
        for name in names.split():
            rel = f"{folder}/{name}.py"
            put(ROOT / rel, runtime / "backend" / rel)
    for pat in (
        "timing/Recorder.cs",
        "timing/ConditionProbe.cs",
        "timing/profiles/*.json",
        "platforms/*.resc",
        "platforms/*.repl",
        "peripherals/*.cs",
        "audio/Pcm3060.cs",
        "scripts/PollTrace.cs",
        "profiling/Observer.cs",
        "hardware/Bridge.cs",
    ):
        for f in ROOT.glob(pat):
            put(f, runtime / "models" / f.relative_to(ROOT))
            if pat.startswith("timing/"):
                put(f, runtime / "backend" / f.relative_to(ROOT))
    examples = PAYLOAD / "resources/examples"
    examples.mkdir(parents=True)
    sys.path.insert(0, str(ROOT))
    from desktop_host import stimulus, seed2

    write(PAYLOAD / "resources/board.json", dict(pads=seed2.PADS, ports=seed2.PORTS,
        analog=seed2.ANALOG, channels=seed2.CHANNELS))
    (PAYLOAD / "resources/demo.pcm").write_bytes(stimulus())
    for name in EXAMPLES:
        src, base = paths(name)
        meta = json.loads(base.with_suffix(".json").read_bytes())
        original = base.with_suffix(".elf")
        if (
            digest(original) != meta["sha256"]
            or digest(src) != meta["sources"][src.name]
            or digest(src.parent / "Makefile") != meta["sources"]["Makefile"]
            or meta["libDaisy"] != REV
        ):
            raise ValueError("Rebuild " + name)
        target = examples / original.name
        sp.run(
            [
                TOOLCHAIN / "bin/arm-none-eabi-strip.exe",
                "--strip-debug",
                "-o",
                arm_path(target.parent) / target.name,
                arm_path(original),
            ],
            check=True,
        )
        with tempfile.TemporaryDirectory() as tmp:
            check = Path(tmp) / "test.bin"
            sp.run(
                [
                    TOOLCHAIN / "bin/arm-none-eabi-objcopy.exe",
                    "-O",
                    "binary",
                    arm_path(target),
                    arm_path(check.parent) / check.name,
                ],
                check=True,
            )
            assert (
                digest(check) == meta["bin_sha256"] == digest(base.with_suffix(".bin"))
            )
        write(
            target.with_suffix(".json"),
            dict(
                sha256=digest(target),
                originalHash=digest(original),
                flash=meta["bin_sha256"],
                libDaisy=REV,
                submodules=meta["submodules"],
            ),
        )
    # Describe the exact runtime independently of NSIS and ZIP compression.
    runtime_files = {
        f.relative_to(runtime).as_posix(): digest(f)
        for f in files(runtime)
    }
    write(runtime / "runtime-files.json", dict(schema=1, version=VERSION, sha256=runtime_files))
    write(
        PAYLOAD / "version.json",
        dict(
            version=VERSION,
            platform="windows-x64",
            release="internal unsigned evaluation",
            runtime_sha256=digest(runtime / "runtime-files.json"),
            renode="1.17.1",
            python="3.14.0",
            timing=dict(worker="runtime/backend/timing/session.py",
                        executable="runtime/SeedTiming.exe",
                        sha256=digest(runtime / "SeedTiming.exe"),
                        capstone="5.0.6"),
        ),
    )
    (PAYLOAD / ".owned").unlink()
    print("Staged", len(files(PAYLOAD)), flush=True)


from artifacts import portable, installer, verify


def main():
    os.chdir(ROOT)
    for f in WORK, RELEASE:
        f.mkdir(exist_ok=True, parents=True)
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument(
        "action",
        choices="clean prepare build stage audit portable installer verify all".split(),
    )
    a = cli.parse_args().action
    if a == "clean":
        return clean()
    if a == "prepare":
        return prepare()
    if a in ("all", "build"):
        native(bundled=True)
    if a in ("all", "build", "stage"):
        stage()
    if a in ("all", "build", "audit"):
        from inventory import audit

        audit(sys.modules[__name__])
    if a in ("all", "portable"):
        portable(sys.modules[__name__])
    if a in ("all", "installer"):
        installer(sys.modules[__name__])
    if a in ("all", "verify"):
        verify(sys.modules[__name__])


if __name__ == "__main__":
    main()

