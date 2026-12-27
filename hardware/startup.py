"""Local, bounded startup evidence. No paths, user input, console lines or image bytes."""
import hashlib
import json
import os
from pathlib import Path
import secrets
import sys
import threading
import time

HINTS = {
    "runtime-discovery": "Repair the local runtime and check per-user storage.",
    "executable-identity": "Restore the complete verified application folder.",
    "workspace": "Check free space and permissions on local data and temporary folders.",
    "firmware-preparation": "Check that the ELF is readable and its layout is supported.",
    "arm-tool": "Verify the ARM tools are present and allowed to run.",
    "local-communication": "Check whether local loopback connections are permitted.",
    "process-creation": "Verify the Renode executable and its runtime are available.",
    "renode-initialization": "Check that Renode can load its dependencies.",
    "peripheral-initialization": "Check the board model and peripheral files.",
    "firmware-upload": "Check the ELF layout and selected board.",
    "connection": "Check loopback availability and system load before retrying.",
    "handshake": "Close the session and retry with the matching runtime.",
    "firmware-startup": "Check the firmware entry point and board profile.",
    "first-execution": "Check CPU startup and the expected peripheral clocks.",
}

class StartupError(RuntimeError):
    pass

class Attempt:
    """One file per attempt. Keep failures separately so successful retries cannot erase them."""
    def __init__(self, operation, folder=None):
        data = getattr(sys, "daisy_data", None)
        self.folder = Path(folder) if folder else (data / "diagnostics" if data else None)
        self.start = time.monotonic()
        self.id = secrets.token_hex(6)
        self.lock = threading.Lock()
        self.events = []
        self.stage = "runtime-discovery"
        self.record = dict(schema=1, operation=operation, attempt=self.id,
                           utc=time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
                           python=sys.version.split()[0], connection="not started",
                           stream="stderr merged into stdout", events=self.events)
        self.step(self.stage)

    def ms(self):
        return round(1000*(time.monotonic()-self.start), 2)

    def step(self, stage, **flags):
        if stage not in HINTS:
            raise ValueError("Unknown startup stage")
        if hasattr(sys, "daisy_mark"):
            sys.daisy_mark("session-" + stage)
        with self.lock:
            self.stage = stage
            if len(self.events) < 32:
                self.events.append([stage, self.ms()])
            self.record.update(flags)

    def observe(self, buffer):
        # Only explicit startup markers and known error classes can leave the private log.
        markers = [(b"DR_MODELS_BEGIN", "peripheral-initialization"),
                   (b"DR_IMAGE_BEGIN", "firmware-upload"), (b"DR_BRIDGE_READY", "connection")]
        if self.record["connection"] != "listening":
            return
        for marker, stage in markers:
            if marker in buffer and not any(x[0] == stage for x in self.events):
                self.step(stage)
        for pattern, label in [(b"10013", "socket access denied"), (b"DllNotFoundException", "native library missing"),
                               (b"UnauthorizedAccessException", "access denied"), (b"Compilation failed", "model compilation failed")]:
            if pattern in buffer:
                self.record["outputCategory"] = label

    def save(self, outcome, error=None, **details):
        self.record.update(outcome=outcome, stage=self.stage, elapsedMs=self.ms(), **details)
        if error is not None:
            self.record.update(exception=type(error).__name__, osCode=getattr(error, "winerror", None) or getattr(error, "errno", None))
        if self.folder is None:
            return False
        try:
            self.folder.mkdir(exist_ok=True, parents=True)
            group = "failed" if error is not None else "recent"
            path = self.folder / f"{group}-{self.id}.json"
            temp = path.with_suffix(".tmp")
            with self.lock:
                raw = json.dumps(self.record, ensure_ascii=True)
            if len(raw)>8192:
                return False
            temp.write_text(raw, encoding="ascii")
            temp.replace(path)
            for old in sorted(self.folder.glob(group+"-????????????.json"),key=lambda p:p.stat().st_mtime,reverse=True)[12:]:
                if len(old.stem.split("-")[-1]) == 12 and all(c in '0123456789abcdef' for c in old.stem.split("-")[-1]):
                    if not old.is_symlink() and old.stat().st_size <= 8192:
                        try:
                            owned = json.loads(old.read_bytes())
                        except (ValueError, UnicodeError):
                            continue
                        if isinstance(owned, dict) and owned.get("attempt") == old.stem.split("-")[-1] and owned.get("schema")==1:
                            old.unlink(missing_ok=True)
            return True
        except OSError:
            return False

    def failure(self, exc, reason="failed", **details):
        kept = self.save(reason, exc, **details)
        code = self.record["osCode"]
        info = f" • OS {code}" if code else ""
        if self.record.get("exitCode") is not None:
            info += f" • exit {self.record['exitCode']}"
        where = f" Diagnostics / failed-{self.id}.json" if kept else ""
        return StartupError(f"{self.stage} • {reason}{info}. {HINTS[self.stage]}{where}")

def verify_runtime(runtime, attempt):
    """Verify the pinned identities of executables used for inspection and Run."""
    attempt.step("executable-identity")
    version = json.loads((runtime.parent/"version.json").read_bytes())
    manifest = (runtime/"runtime-files.json").read_bytes()
    if hashlib.sha256(manifest).hexdigest() != version['runtime_sha256']:
        raise ValueError("Runtime manifest mismatch")
    identities = json.loads(manifest)['sha256']
    for key in ("renode/renode.exe", "python/python.exe"):
        file = runtime / key
        if not file.resolve(strict=True).is_relative_to(runtime.resolve()):
            raise ValueError("Executable outside runtime")
        with file.open("rb") as stream:
            digest = hashlib.file_digest(stream,"sha256").hexdigest()
        if identities[key] != digest:
            raise ValueError("Executable mismatch")
        attempt.record.setdefault('tools',{})[file.name] = digest


def peak_resident_mib(proc):
    """Read the owned Windows child's peak resident pages without opening a PID."""
    if os.name != "nt" or not isinstance(getattr(proc, "_handle", None), int):
        return None
    import ctypes as c
    class Memory(c.Structure):
        _fields_ = [("size", c.c_uint32), ("faults", c.c_uint32),
                    ("peak", c.c_size_t), ("other", c.c_size_t*7)]
    data = Memory()
    data.size = c.sizeof(data)
    if c.windll.psapi.GetProcessMemoryInfo(c.c_void_p(proc._handle), c.byref(data), data.size):
        return data.peak >> 20
    return None


class StartupWatch:
    """Bound both inactivity and total work. Progress never implies readiness."""
    def __init__(self, now, interval):
        self.interval = interval
        self.deadline = now + interval
        self.hard_stop = now + 2.5*interval
        self.last = self.previous_poll = now
        self.longest_gap = 0
        self.recovered_gap = 0
        self.stage = None
        self.peak = None
        self.first = False

    def observe(self, now, stage, peak, first):
        # A spinner, CPU time or repeated console chatter cannot renew a lease.
        # Require a new script milestone, the first output, or additional loaded
        # pages while the Windows runtime is still starting.
        gap = now - self.previous_poll
        self.longest_gap = max(self.longest_gap, gap)
        # Accept spends at most 200 ms between polls. If the observer itself
        # disappeared for an entire lease while the child was still starting,
        # discount one bounded gap, never a series of merely slow polls.
        # No restart, replay or additional credit for an already expired lease.
        if (self.interval > 0 and gap >= self.interval and not self.recovered_gap
                and self.previous_poll < self.deadline and now < self.hard_stop
                and stage in ("renode-initialization", "peripheral-initialization",
                              "firmware-upload", "connection")):
            self.recovered_gap = min(gap, 2*self.interval)
            self.hard_stop += self.recovered_gap
            self.deadline += self.recovered_gap
        self.previous_poll = now
        progress = self.stage is not None and stage != self.stage
        progress |= first and not self.first
        if peak is not None:
            progress |= (stage == "renode-initialization" and self.peak is not None
                         and peak >= self.peak+2)
            if self.peak is None or peak >= self.peak+2:
                self.peak = peak
        self.stage, self.first = stage, first
        if progress and now < self.deadline:
            self.last = now
            self.deadline = min(self.hard_stop, now+self.interval)
        return self.deadline-now

