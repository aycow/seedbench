"""Build the Windows download plan and isolate the files actually conveyed."""
import hashlib
import json
import os
import shutil
import subprocess
import zipfile
from pathlib import Path


def prepare(c):
    pins = json.loads((c.DIST / "pins.json").read_bytes())
    renode = "renode-1.17.1.windows-portable.zip"
    pins[renode] = dict(
        url="https://github.com/renode/renode/releases/download/v1.17.1/" + renode,
        sha256="226e7f984e9532847733ef3befe11063a225991e6ad7e7c1423d1f59edf2e744",
    )
    core = c.WORK / "core"
    if core.exists():
        if core.resolve() != c.ROOT / "out/seedbench/pack/core" or not (core / "version.json").is_file():
            raise ValueError("Unexpected core directory")
        shutil.rmtree(core)
    plan = []
    sources = {}
    for archive, prefix, label in (
        (c.CACHE / renode, "runtime/renode/", "Renode 1.17.1"),
        (c.CACHE / "python.zip", "runtime/python/", "Python 3.14.0"),
        (c.CACHE / "capstone-5.0.6-py3-none-win_amd64.whl", "runtime/vendor/", "Capstone 5.0.6"),
    ):
        name = archive.name
        pin = pins[name]
        if c.digest(archive) != pin["sha256"]:
            raise ValueError(name)
        plan.append(("archive", name, pin["url"], archive.stat().st_size, pin["sha256"], label))
        with zipfile.ZipFile(archive) as z:
            for entry in z.infolist():
                if entry.is_dir():
                    continue
                path = Path(entry.filename)
                if name == renode:
                    path = Path(*path.parts[1:])
                rel = prefix + path.as_posix()
                if not (c.PAYLOAD / rel).is_file():
                    continue
                if rel in sources or path.is_absolute() or ".." in path.parts:
                    raise ValueError(rel)
                sources[rel] = (name, entry.filename, hashlib.sha256(z.read(entry)).hexdigest())
    # Only the upstream interpreter's own directory may carry these DLLs.
    for rel in ("vcruntime140.dll", "runtime/vcruntime140.dll"):
        if (c.PAYLOAD / rel).exists():
            raise ValueError("Unexpected duplicate VC runtime " + rel)
    if (c.PAYLOAD / "runtime/renode/PacketDotNet.dll").exists():
        raise ValueError("Network packet processing is outside the Windows install plan")
    pending = []
    for file in c.files(c.PAYLOAD):
        rel = file.relative_to(c.PAYLOAD).as_posix()
        digest = c.digest(file)
        if rel in sources:
            name, member, expected = sources[rel]
            if digest != expected:
                raise ValueError(rel)
        else:
            name, member = "core", "-"
            binaries = {"SeedBench.exe", "runtime/SeedTiming.exe", "runtime/SeedTiming-M30.exe", "runtime/SeedAudio33.dll"}
            binaries.update("resources/examples/" + n + ".elf" for n in c.EXAMPLES)
            if rel.startswith(("runtime/renode/", "runtime/python/", "runtime/vendor/")) or (
                file.suffix.lower() in (".exe", ".dll", ".elf", ".so", ".pyd", ".zip", ".a", ".lib")
                and rel not in binaries
            ):
                raise ValueError("Unclassified file " + rel)
            pending.append((file, core / rel))
        plan.append((name, member, rel, file.stat().st_size, digest))
    for file, dest in pending:
        c.put(file, dest)
    plan_file = c.WORK / "plan.tsv"
    plan_file.write_bytes("".join("\t".join(map(str, row)) + "\n" for row in plan).encode())
    helper = c.WORK / "Acquire.exe"
    csc = Path(os.environ["SystemRoot"]) / "Microsoft.NET/Framework64/v4.0.30319/csc.exe"
    subprocess.run([
        csc, "/nologo", "/target:winexe", "/platform:x64", "/optimize+",
        "/r:System.IO.Compression.dll", "/r:System.Windows.Forms.dll", "/r:System.Drawing.dll",
        "/resource:" + str(plan_file) + ",Plan", "/win32icon:" + str(c.ROOT / "desktop/src-tauri/icons/icon.ico"),
        "/out:" + str(helper), c.DIST / "Acquire.cs",
    ], check=True)
    return core, helper
