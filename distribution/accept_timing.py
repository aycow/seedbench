"""Local evaluation check. Extract archives without executing Setup or editing the registry."""
from contextlib import contextmanager
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
import zipfile

from test_runtime import ROOT, environment, backend

sys.path.insert(0, str(ROOT / ".deps/m20/verify"))
import psutil

sys.path.insert(0, str(ROOT / ".deps/m20/verify"))
import pefile

OUT = ROOT / "out/seedbench"
PACK = OUT / "pack"


def check(ok, msg):
    if not ok:
        raise ValueError(msg)


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def load(path):
    return json.loads(path.read_bytes())


@contextmanager
def unpack(kind, seven_zip):
    """Inspect the resulting installer payload, including the generated .incoming layer."""
    name = "SeedBench-0.1.0-alpha.1-" + ("Portable-x64.zip" if kind == "portable" else "Setup-x64.exe")
    src = OUT / "release" / name
    info = load(OUT / "release/build.json")
    check(sha(src) == info["artifacts"][name], "Archive mismatch")
    manifest = {row["file"]: row["sha256"]
                for row in load(OUT / "M24-runtime-inventory.json")["files"]}
    with tempfile.TemporaryDirectory(prefix=kind + " ", dir=PACK / "temp") as dest:
        base = Path(dest)
        if kind == "portable":
            with zipfile.ZipFile(src) as z:
                z.extractall(base)
            home = base / "SeedBench"
        else:
            subprocess.run([seven_zip, "x", "-y", "-o" + dest, src],
                           stdout=subprocess.DEVNULL, check=True)
            home = base / ".incoming"
        files = {p.relative_to(home).as_posix(): sha(p) for p in home.rglob("*") if p.is_file()}
        if kind == "installer":
            files.pop("Uninstall.exe", None)
        check(files == manifest, "Different payload " + str(set(files) ^ set(manifest))[:500])
        runtime = home / "runtime/runtime-files.json"
        check(load(home / "version.json")["runtime_sha256"] == sha(runtime), "Runtime manifest")
        expected = {k.removeprefix("runtime/"): v for k, v in files.items()
                    if k.startswith("runtime/") and k != "runtime/runtime-files.json"}
        check(load(runtime)["sha256"] == expected, "Runtime file mismatch")
        # A successful run on a developer machine can silently use its system CRT.
        # Check PE imports against each loader directory before launching anything.
        crt = files["runtime/python/vcruntime140.dll"]
        local = []
        for name in ("SeedBench.exe", "runtime/SeedTiming.exe", "runtime/python/python314.dll",
                     "runtime/vendor/capstone/lib/capstone.dll"):
            with pefile.PE(str(home / name), fast_load=True) as pe:
                pe.parse_data_directories(directories=[pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_IMPORT"]])
                dlls = [f.dll.decode().lower() for f in pe.DIRECTORY_ENTRY_IMPORT]
            for dll in dlls:
                if dll.startswith(("vcruntime", "msvcp1")):
                    required = Path(name).with_name(dll).as_posix()
                    check(files.get(required) == crt, "Missing app-local CRT " + required)
                    local.append(required)
        yield home, base, dict(archive=sha(src), verified_files=len(files), runtime_files=len(expected),
                               crt_imports=local)


def job(base, home, env, name, request, expected_error=False):
    work = base / ("Job \u03a9 " + name)
    work.mkdir()
    path = work / "request.json"
    path.write_text(json.dumps(request), encoding="utf-8")
    runtime = home / "runtime"
    cmd = [runtime / "python/python.exe", "-I", "-B", "-X", "utf8", "-u",
           runtime / "launch.py", "--timing", path]
    seen = set()
    started = time.monotonic()
    external = set()
    console = (Path(env["SystemRoot"]) / "System32/conhost.exe").resolve()
    with subprocess.Popen(cmd, cwd=base, env=env, stdin=subprocess.DEVNULL) as proc:
        process = psutil.Process(proc.pid)
        while proc.poll() is None:
            if time.monotonic() - started > 180:
                proc.kill()
                raise TimeoutError(name)
            try:
                for child in [process, *process.children(recursive=True)]:
                    exe = Path(child.exe()).resolve()
                    seen.add(exe.name.lower())
                    if exe != console and not exe.is_relative_to(home):
                        external.add(exe.name)
            except (psutil.NoSuchProcess, psutil.AccessDenied):
                pass
            time.sleep(.045)
    result = dict(sampled_processes=sorted(seen), seconds=round(time.monotonic()-started, 3))
    check(not external, f"External executable(s) sampled: {external}")
    if expected_error and not (work / "status.json").exists():
        msg = (base / "Local/SeedBench/last-error.log").read_text(encoding="utf-8")
        check(proc.returncode and "Missing internal Capstone DLL" in msg, name)
        check(not (work / "report.json").exists(), name)
        result["diagnostic"] = "Missing internal Capstone DLL"
        return result
    status = load(work / "status.json")
    if expected_error:
        check(proc.returncode and status["state"] == "error" and not (work / "report.json").exists(), name)
        result["diagnostic"] = status["message"][:160]
        return result
    check(not proc.returncode and status["state"] == "done", str(status))
    report = load(work / "report.json")
    h = report["trace"]
    sid = report["session"]
    check(h["complete"] and not h["drops"] and h["observed_slots"] > 0, name)
    check(h["decoder"] == "capstone 5.0.6" and h["encoding"] == "deflate", "Codec mismatch")
    check(h["predicate_probe_sha256"] == sha(runtime / "models/timing/ConditionProbe.cs"), "Probe")
    check(h["capture_sha256"] == sha(runtime / "models/timing/Recorder.cs"), "Recorder")
    check(sid["trace_sha256"] == sha(work / "capture.dtrace"), "Trace digest")
    check(sid["analyzer_sha256"] == sha(runtime / "SeedTiming.exe"), "Analyzer digest")
    check(report["sensitivity"]["firmware"] == report["firmware"] == request["sha256"], "ELF digest")
    return dict(result, mode=sid["mode"], firmware=report["firmware"], trace=sid["trace_sha256"],
                analyzer=sid["analyzer_sha256"], slots=h["observed_slots"], decoder=h["decoder"],
                gnu_width_checks=h["gnu_width_checks"], predicates=len(h["predicates"]))


def check_recovery(base, home, env):
    import msvcrt

    req = base / "Cancelled \u03a9" / "request.json"
    identity = os.path.normcase(os.path.normpath(str(req))).encode("utf-8")
    prefix = "run-" + hashlib.sha256(identity).hexdigest()[:16] + "-"
    sessions = base / "Local/SeedBench/sessions"
    sessions.mkdir(exist_ok=True, parents=True)
    stale, active, other = (sessions / (prefix + "aborted"), sessions / (prefix + "active"),
                            sessions / "run-another")
    for entry in (stale, active, other):
        entry.mkdir()
        (entry / ".daisy-session").write_bytes(b"M20")
        (entry / "data").mkdir()
        (entry / "data/input").write_bytes(b"fixture")
    cmd = [home / "runtime/python/python.exe", "-I", "-B",
           home / "runtime/launch.py", "--reap-timing", req]
    with (active / ".daisy-session").open("r+b") as lock:
        msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
        status = subprocess.run(cmd, cwd=base, env=env, timeout=15)
        check(status.returncode == 1 and active.exists() and other.exists() and not stale.exists(),
              "Reaper skipped stale session or removed a protected one")
    subprocess.run(cmd, cwd=base, env=env, timeout=15, check=True)
    check(not active.exists() and other.exists(), "Reaper must preserve unrelated sessions")
    shutil.rmtree(other)
    return "matched stale, retained locked and unrelated, recovered after unlock"


def exercise(home, base, result):
    env = environment()
    for key, folder in (("LOCALAPPDATA", "Local"), ("APPDATA", "Roaming"), ("TEMP", "Temp"),
                        ("TMP", "Temp"), ("USERPROFILE", "Profile")):
        target = base / folder
        target.mkdir(exist_ok=True)
        env[key] = str(target)
    env.update(PYTHONPATH="Z:\\missing", LIBCAPSTONE_PATH="Z:\\missing",
               DOTNET_ROOT="Z:\\missing", DAISY_TIMING_EXE="Z:\\missing")
    result["lease_fixture"] = check_recovery(base, home, env)
    # Simulate a user's ELF outside the installation, including a non-ASCII filename.
    elf = base / "Example \u03a9.elf"
    shutil.copyfile(home / "resources/examples/controls.elf", elf)
    digest = sha(elf)
    with backend(home, env=env) as (call, _):
        check(call("info")["pads"], "No board")
        check(call("image", firmware=str(elf))["hash"] == digest, "Image inspection")
    request = dict(schema=1, elf=str(elf), board="seed3", input="test", preset="quick", sha256=digest)
    result["fresh"] = job(base, home, env, "capture", request)
    replay = dict(request, trace=str(base / "Job \u03a9 capture/capture.dtrace"))
    result["replay"] = job(base, home, env, "replay", replay)
    a, b = result["fresh"], result["replay"]
    check(a["mode"] == "fresh" and b["mode"] == "replay", "Wrong mode")
    check(a["trace"] == b["trace"] and a["slots"] == b["slots"], "Replay mismatch")
    result["mismatch"] = job(base, home, env, "wrong", dict(replay, sha256="0"*64), True)
    check("changed" in result["mismatch"]["diagnostic"], "Wrong failure")
    dll = home / "runtime/vendor/capstone/lib/capstone.dll"
    dll.rename(base / "held.dll")
    try:
        result["missing_dll"] = job(base, home, env, "missing", request, True)
        check(result["missing_dll"]["diagnostic"] == "Missing internal Capstone DLL", "Wrong failure")
    finally:
        (base / "held.dll").rename(dll)
    check(not list((base / "Local/SeedBench/sessions").glob("run-*")), "Stale session")
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kind", choices=("portable", "installer", "both"))
    parser.add_argument("--seven-zip", default=r"C:\Program Files\7-Zip\7z.exe")
    args = parser.parse_args()
    (PACK / "temp").mkdir(exist_ok=True, parents=True)
    for kind in (("portable", "installer") if args.kind == "both" else (args.kind,)):
        with unpack(kind, args.seven_zip) as (home, base, data):
            data["kind"] = kind
            data["scope"] = "Same-host extracted payload only. No installation or clean OS."
            exercise(home, base, data)
        (PACK / (kind + "-acceptance.json")).write_text(json.dumps(data, indent=2)+"\n")
        print(data, flush=True)
