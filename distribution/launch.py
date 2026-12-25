"""Isolated entry point for the Windows desktop host. No pip, shell or checkout."""

import sys
import time
import os

trace = os.environ.get("DAISY_STARTUP_TRACE")
def mark(event):
    if trace:
        try:
            with open(trace + ".worker", "a", encoding="utf-8") as log:
                log.write(f"{time.time_ns()} {event}\n")
        except OSError:
            pass

sys.daisy_mark = mark
mark("python-entry")
import atexit
import json
import msvcrt
from pathlib import Path
import shutil
import tempfile

RUNTIME = Path(__file__).resolve().parent
HOME = RUNTIME.parent
DATA = Path(os.environ["LOCALAPPDATA"]) / "SeedBench"
sys.path.insert(0, str(RUNTIME / "backend"))
sys.daisy_data = DATA
creator = os.environ.get("DAISY_FRONTEND_PID", "")
if creator.isdecimal() and len(creator)<=10:
    sys.daisy_cancel = DATA/("cancel-"+creator)
from hardware.startup import Attempt, verify_runtime
startup = Attempt("backend")

def diagnose(kind, exc, tb):
    message = startup.failure(exc, "backend initialization failed")
    print(json.dumps(dict(error=str(message))), flush=True)

sys.excepthook = diagnose
DATA.mkdir(parents=True, exist_ok=True)
if sys.argv[1:2] not in (["--timing"], ["--reap-timing"]):
    verify_runtime(RUNTIME, startup)
startup.step("workspace")
# Renode uses ANSI LoadLibrary for a native copy in its temp folder.
# Keep the actual session private even when neither profile nor TEMP is ASCII.
# CPython 3.14 on Windows gives mode 0700 an explicit user/admin ACL.
# Persist a random location token in the profile for stale-session recovery.
def private_root():
    import secrets
    import re

    token = DATA / "session-id"
    parent = Path(os.environ["PROGRAMDATA"])
    if not parent.is_absolute() or not str(parent).isascii():
        raise RuntimeError("Renode needs an ASCII ProgramData or per-user TEMP directory")
    if not token.exists():
        # Publish the location only after creating the ACL and ownership marker.
        ident = secrets.token_hex(24)
        proof = secrets.token_hex(32)
        root = parent / ("SeedBench-" + ident)
        root.mkdir(mode=0o700)
        owner = root / ".daisy-owner"
        owner.write_text(proof, encoding="ascii")
        tmp = DATA / ident
        tmp.write_text(ident + " " + proof, encoding="ascii")
        try:
            tmp.rename(token)  # On Windows this cannot replace a concurrent winner.
        except FileExistsError:
            tmp.unlink()
            owner.unlink()
            root.rmdir()
    ident, proof = token.read_text(encoding="ascii").split()
    if not re.fullmatch("[0-9a-f]{48}", ident) or not re.fullmatch("[0-9a-f]{64}", proof):
        raise RuntimeError("Invalid session-id in local SeedBench data")
    root = parent / ("SeedBench-" + ident)
    owner = root / ".daisy-owner"
    if root.is_junction() or root.is_symlink() or owner.read_text() != proof:
        raise RuntimeError("Unsafe session directory")
    return root


def local_sessions():
    # Prefer a user-owned temp directory, including its verified Windows short alias.
    import ctypes
    for parent in (DATA, Path(tempfile.gettempdir())/"SeedBench"):
        try:
            folder = parent/"sessions"
            folder.mkdir(parents=True, exist_ok=True, mode=0o700)
            if not str(folder).isascii():
                alias = ctypes.create_unicode_buffer(32768)
                count = ctypes.windll.kernel32.GetShortPathNameW(str(folder),alias,len(alias))
                if not (0 < count < len(alias) and alias.value.isascii() and folder.samefile(alias.value)):
                    continue
                folder = Path(alias.value)
            with tempfile.TemporaryFile(dir=folder):
                pass
            return folder
        except OSError:
            continue
    folder = private_root()/"sessions"
    folder.mkdir(exist_ok=True,mode=0o700)
    with tempfile.TemporaryFile(dir=folder):
        pass
    return folder

SESSIONS = local_sessions()


# Recover only our reserved session trees, with a live-owner lock and marker.
def acquire(path):
    handle = path.open("r+b")
    try:
        msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
    except OSError:
        handle.close()
        raise
    return handle


timing = sys.argv[1:2] == ["--timing"]
reap = sys.argv[1:2] == ["--reap-timing"]
prefix = "run-"
if timing or reap:
    import hashlib

    if len(sys.argv) != 3 or not Path(sys.argv[2]).is_absolute():
        raise SystemExit("Expected an absolute timing request path")
    # Never read a cleanup path from the job or walk outside SESSIONS.
    identity = os.path.normcase(os.path.normpath(sys.argv[2])).encode("utf-8")
    prefix += hashlib.sha256(identity).hexdigest()[:16] + "-"


def remove_session(stale):
    marker = stale / ".daisy-session"
    if stale.is_symlink() or stale.is_junction() or not marker.is_file() or marker.is_symlink():
        return
    with acquire(marker) as old:
        if old.read() != b"M20":
            return
        # Keep the marker until the last child is gone so transient locks
        # after Windows Job termination can be retried safely.
        for child in stale.iterdir():
            if child == marker:
                continue
            if child.is_symlink() or not child.is_dir():
                child.unlink()
            elif child.is_junction():
                child.rmdir()
            else:
                shutil.rmtree(child)
    marker.unlink()
    stale.rmdir()


for attempt in range(20 if reap else 1):
    busy = False
    for stale in SESSIONS.glob((prefix if reap else "run-") + "*"):
        try:
            remove_session(stale)
        except FileNotFoundError:
            continue
        except OSError:
            busy = True
    if not busy:
        break
    if reap:
        time.sleep(.05)
if reap:
    raise SystemExit(1 if busy else 0)

run = Path(tempfile.mkdtemp(prefix=prefix, dir=SESSIONS))
marker = run / ".daisy-session"
lease = marker.open("x+b")
msvcrt.locking(lease.fileno(), msvcrt.LK_NBLCK, 1)
lease.write(b"M20")
lease.flush()


@atexit.register
def cleanup():
    os.chdir(RUNTIME)
    lease.close()
    try:
        remove_session(run)
    except OSError:
        pass


# Relative filenames protect Renode monitor command parsing from arbitrary user paths.
folders = ("platforms", "peripherals", "audio", "hardware", "profiling", "scripts")
if timing:
    folders += ("timing",)
for folder in folders:
    source = RUNTIME / "models" / folder
    shutil.copytree(source, run / folder)
sys.path[:0] = [str(RUNTIME / "backend/scripts"), str(RUNTIME / "backend")]
sys.daisy_root = run
sys.daisy_runtime = RUNTIME
os.chdir(run)
system = Path(os.environ["SystemRoot"])
os.environ["PATH"] = os.pathsep.join(map(str, [system / "System32", system]))
for name in list(os.environ):
    if name.upper().startswith(
        ("PYTHON", "DOTNET_", "CORECLR_", "DAISY_", "COMPLUS_", "RENODE_")
    ):
        del os.environ[name]
os.environ.update(
    DOTNET_MULTILEVEL_LOOKUP="0",
    DOTNET_CLI_TELEMETRY_OPTOUT="1",
    TEMP=str(run),
    TMP=str(run),
)
tempfile.tempdir = str(run)


startup.step("runtime-discovery")
mark("models-staged")
if timing:
    # Keep optional decoding dependencies out of the interactive startup path.
    sys.path[:0] = [str(RUNTIME / "vendor"), str(RUNTIME / "backend/timing")]
    capstone = RUNTIME / "vendor/capstone/lib"
    if not (capstone / "capstone.dll").is_file():
        raise FileNotFoundError("Missing internal Capstone DLL")
    os.environ["LIBCAPSTONE_PATH"] = str(capstone)
    sys.argv = ["session.py", sys.argv[2]]
    import session
    sys.exit(session.main())
else:
    import desktop_host
    mark("imports-complete")
    startup.save("ready")
    desktop_host.main()
