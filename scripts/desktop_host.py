"""Private desktop pipe protocol. Run from the prepared project root."""
import base64
from collections import deque
import json
import math
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import threading
import time

from run import ROOT, OUT, RENODE, artifact, execute, wav
from build import digest
from check_elf import inspect, handoff
from hardware import seed2
from hardware.board import Board, validate
from hardware.session import Session
from hardware.startup import Attempt
from live.controller import Controller
from live.engine import FileClock
from profile_firmware import profile

# Keep optional developer dependencies local. The normal venv takes precedence.
if not hasattr(sys,"daisy_runtime"):
    sys.path.append(str(ROOT/".deps/live-python"))
MINIMAL_ONLY = ("filter", "echo", "diagnostic")
EXAMPLES = MINIMAL_ONLY + ("controls", "passthrough", "biquad", "delay", "reverb", "half", "dsp", "ambience")
RATE = 48000


mark = getattr(sys, "daisy_mark", lambda event: None)


def encode(raw):
    return base64.b64encode(raw).decode("ascii")


def read_file(name, suffix, limit):
    path = Path(name)
    if path.suffix.lower() != suffix or path.stat().st_size > limit or not path.is_file():
        raise ValueError(f"Choose a {suffix} file up to {limit//1048576} MiB")
    return path


def read_json(name, suffix, limit):
    path = read_file(name, suffix, limit)
    with path.open("rb") as stream:
        data = stream.read(limit + 1)
    if len(data) > limit:
        raise ValueError(f"Choose a {suffix} file up to {limit//1048576} MiB")

    def reject(token):
        raise ValueError("Unsupported number")

    def number(token):
        value = float(token)
        return value if math.isfinite(value) else reject(token)

    def unique(pairs):
        obj = dict(pairs)
        if len(obj) != len(pairs):
            raise ValueError("Duplicate field")
        return obj

    try:
        return json.loads(data.decode("utf-8-sig"), parse_float=number,
                          parse_constant=reject, object_pairs_hook=unique)
    except (ValueError, RecursionError) as exc:
        raise ValueError(f"Invalid {suffix} JSON. Use UTF-8, unique fields and finite numbers.") from exc


def write_file(name, suffix, content):
    path = Path(name)
    if path.suffix.lower() != suffix:
        raise ValueError(f"Choose a {suffix} path")
    tmp = None
    try:
        with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as f:
            tmp = Path(f.name)
            f.write(content)
        os.replace(tmp, path)
    finally:
        if tmp is not None:
            tmp.unlink(missing_ok=True)


def stimulus():
    # Original stereo plucks, at the input of the digital codec only.
    clip = bytearray()
    for k, note in enumerate((48, 55, 63, 67, 46, 53, 62, 65)):
        omega = math.tau*440*2**((note-69)/12)
        for n in range(12000):
            t = n/RATE
            env = min(1, t*160, (0.25-t)*160)*math.exp(-9*t)*12800
            clip += wav.PAIR.pack(round(env*(math.sin(omega*t)+.29*math.sin(3*omega*t))),
                                  round(env*(math.sin(1.5*omega*t)+.25*math.sin(2*omega*t))))
    return bytes(clip)


def firmware(ref):
    if ref.startswith("example:") and ref[8:] in EXAMPLES:
        name = ref[8:]
        if hasattr(sys, "daisy_runtime"):
            folder = sys.daisy_runtime.parent / "resources/examples"
            if not (folder / (name + ".elf")).is_file():
                raise ValueError("This example is unavailable in this installation. Open your own authorized ELF.")
        elif name in MINIMAL_ONLY:
            elf = ROOT / "out/m25/demos/runtime" / (name + ".elf")
            if not elf.is_file() or not elf.with_suffix(".json").is_file():
                raise ValueError("Build the original examples with python examples/minimal/build.py")
            if digest(elf) != json.loads(elf.with_suffix(".json").read_bytes())["sha256"]:
                raise ValueError("Example differs from its build manifest. Rebuild the original examples.")
            return elf
        return artifact(name)
    return read_file(ref, ".elf", 32 << 20)


def resolve(project, path):
    result = {}
    for field, suffix in (("firmware", ".elf"), ("audioFile", ".wav")):
        value = project.get(field, "")
        if not isinstance(value, str):
            raise ValueError("Expected a project asset filename")
        if (not value or (field == "audioFile" and value == "demo") or
                (field == "firmware" and value.startswith("example:") and value[8:] in EXAMPLES)):
            result[field] = value
            continue
        if (not value.lower().endswith(suffix) or any(c in value for c in "/\\:") or
                any(ord(c) < 32 for c in value) or Path(value).name != value or
                (hasattr(os.path, "isreserved") and os.path.isreserved(value))):
            raise ValueError("Project assets must be sibling filenames")
        sibling = path.parent/value
        if sibling.is_symlink() or getattr(sibling, "is_junction", lambda: False)():
            raise ValueError("Choose a regular sibling file for the project asset")
        result[field] = str(sibling)
    return result


def load_project(name):
    path = Path(name)
    p = read_json(path, ".daisy", 2 << 20)
    if (not isinstance(p, dict) or type(p.get("version")) is not int or
            p["version"] != 1 or p.get("board") not in ("seed2-dfm", "seed3")):
        raise ValueError("Expected a version 1 Seed3 or Seed2 DFM project")
    return dict(project=p, **resolve(p, path))


def cold_profile(elf, overhead, workspace, board):
    reset = {"seed3": "seed3", "seed2-dfm": "reset"}[board]
    # A separate boot using reset pin state. Never touch a running Session.
    report = profile(elf, None, 240, callback_name=None, folded_from=180, with_adc=True, workspace=workspace, board=board)
    lines = (workspace/"renode.folded").read_text(encoding="utf-8-sig").splitlines()
    report["folded"] = [s for s in lines if s.strip() and not s.startswith(" ")][:5000]
    report["folded_rows"] = len(lines)
    if overhead:
        start = time.perf_counter()
        execute(workspace.name+"/reference", [f"$elf=@out/{workspace.name}/observed.elf", f"include @platforms/{reset}.resc", *handoff(elf.read_bytes()),
                "include @peripherals/H750Adc.cs", "machine LoadPlatformDescription @platforms/controls.repl",
                'emulation RunFor "0.180"', 'emulation RunFor "0.060"'])
        report["plain_wall_seconds"] = time.perf_counter()-start
    return report


class Desktop:
    def __init__(self):
        OUT.mkdir(exist_ok=True)
        self.temp = tempfile.TemporaryDirectory(prefix="desktop-", dir=OUT)
        self.workspace = Path(self.temp.name)
        self.app = Controller(ROOT, RENODE, self.workspace)
        self.source = self.output = b""
        self.last_scope = self.preview = None
        self.scope_deadline = 0
        self.stop_feed = threading.Event()
        self.thread = None
        self.paused = False
        self.speed = None
        self.cursor = 0
        self.latency = None
        self.error = None
        self.samples = deque(maxlen=12)
        self.image = None
        self.recording = False
        # Raw processed take, one explicitly requested live session only.
        self.capture = None
        self.take = []
        self.render_stats = None

    def close(self):
        if self.app.engine:
            self.app.engine.muted = True
        self.stop_feed.set()
        if self.thread:
            self.thread.join(2)
            self.thread = None
        engine = self.app.engine
        self.app.stop()
        if self.capture is not None:
            self.output = bytes(self.capture)
            self.app.last["take_frames"] = len(self.output)//4
            self.capture = None
        if self.preview is not None:
            self.app.last.update(self.preview.telemetry())
            self.preview = None
        if engine and self.recording:
            self.take = list(engine.board.events)
        self.paused = False
        self.last_scope = None

    def check(self, req):
        elf = firmware(req["firmware"])
        if digest(elf) != req["hash"]:
            raise ValueError("ELF fingerprint changed. Open the trusted firmware again.")
        return elf

    def tap(self, adc, dac):
        # Worker thread only. Do not retain input or record a muted session.
        clip = self.capture
        if clip is not None and self.app.engine is not None and not self.app.engine.muted:
            remaining = RATE*120*4 - len(clip)
            if remaining > 0:
                clip.extend(dac[:remaining])
        now = time.monotonic()
        if now > self.scope_deadline:
            return
        if self.last_scope is None or now-self.last_scope[0] >= .048:
            self.last_scope = (now, bytes(adc[-4096:]), bytes(dac[-4096:]))

    def feed(self):
        try:
            self.preview.run(self.stop_feed, lambda: self.paused)
        except Exception as exc:
            self.app.engine.muted = True
            self.error = str(exc)

    def audio_packet(self, lane):
        if lane == "input":
            return self.source
        if lane == "output":
            return self.output
        if lane != "scope" or not self.app.engine:
            return b""
        # One overwrite slot. The first request arms the tap for the next block.
        self.scope_deadline = time.monotonic()+.25
        self.app.engine.tap = self.tap
        scope = self.last_scope
        return scope[1]+scope[2] if scope else b""

    def status(self, compact=False):
        data = self.app.telemetry()
        if self.capture is not None:
            data["take_frames"] = len(self.capture)//4
        data["file_backpressure_waits"] = getattr(self, "backpressure_waits", 0)
        data.setdefault("file_pacing_slip_s", getattr(self, "pacing_slip_s", 0))
        data["startup_wait_s"] = getattr(self, "startup_wait_s", 0.)
        data["startup_waits"] = getattr(self, "startup_waits", 0)
        data.setdefault("file_prefill_s", getattr(self,"prefill_s",None))
        if self.preview is not None:
            data.update(self.preview.telemetry())
            self.cursor = self.preview.cursor
        if self.error:
            data.update(state="fault", fault=self.error)
        if self.app.engine:
            now = time.monotonic()
            n = data["rendered_frames"]
            self.samples.append((now,n))
            t0, n0 = self.samples[0]
            if data.get("peripheral_only"):
                self.speed = None
            elif now-t0 > .05:
                self.speed = (n-n0)/RATE/(now-t0)
            data.update(pid=self.app.session.proc.pid, speed=self.speed,
                        paused=self.paused, cursor=self.cursor, latency=self.latency)
            scope = self.last_scope
            if compact:
                # Do not send observer internals or timing history to the WebView.
                data = {k: data[k] for k in ("state", "fault", "speed", "paused", "muted",
                        "input_frames", "output_frames", "input_overruns", "output_underruns",
                        "latency", "health", "controls", "command_error", "direct_audio", "primed", "peripheral_only",
                        "preview_missed_frames", "preview_late_callbacks", "preview_recoveries",
                        "preview_resyncs", "preview_refilling", "preview_rate_x", "preview_peak_late_ms", "preview_lead_ms",
                        "preview_headroom_ms", "preview_prefill_s", "progress_age_ms",
                        "cursor", "ended", "monitor", "take_frames", "preview_presented_frames", "preview_policy",
                        "preview_recovery_frames", "preview_opening_ms", "preview_minimum_ms",
                        "preview_adjustments", "preview_control_id", "preview_control_ms") if k in data}
            elif scope:
                data.update(scope=[encode(scope[1]),encode(scope[2])])
        return data

    def render(self, req):
        elf = self.check(req)
        raw = self.source
        if not raw:
            raise ValueError("Import a stereo clip first")
        tail = int(req.get("tail", 96))
        if not 0 <= tail <= 48000:
            raise ValueError("Choose 0 to 48000 tail frames")
        pcm = raw+bytes(4*tail)
        start = time.perf_counter()
        with Session(ROOT, RENODE, elf, workspace=self.workspace, board=self.app.board) as session:
            board = Board(session, req["panel"])
            board.advance(200_000_000)
            if not session.wait_for_audio(board, 10_000_000_000):
                raise ValueError("No SAI audio after 10 virtual seconds. Use buffered Run to observe GPIO.")
            if req.get("replay"):
                board.replay(read_json(req["replay"], ".json", 8 << 20))
            t = time.perf_counter()
            before = session.stats()
            rendered = bytearray()
            for i in range(0, len(pcm), 32768):
                rendered += board.exchange(pcm[i:i+32768])
            elapsed = time.perf_counter()-t
            state = session.health()
            if (state["slots"]-before["slots"] != len(pcm)//2 or
                    any(state[k] for k in ("underruns","overruns","tx_errors","rx_errors"))):
                raise ValueError("Capture failed SAI or DMA integrity checks")
            pins = board.outputs()
        self.output = bytes(rendered)
        self.render_stats = dict(health=state, controls=pins, speed=len(pcm)/4/RATE/elapsed,
                                 elapsed=elapsed, wall=time.perf_counter()-start)
        return self.render_stats if req.get("binary") else dict(pcm=encode(self.output), **self.render_stats)

    def dispatch(self, req):
        op = req["op"]
        if op == "info":
            return dict(pads=seed2.PADS, ports=seed2.PORTS, analog=seed2.ANALOG, channels=seed2.CHANNELS)
        if op == "open":
            return load_project(req["path"])
        if op == "save":
            p = req["project"]
            path = Path(req["path"])
            resolve(p, path)
            if req.get("assets"):
                for name, source in req["assets"].items():
                    if name not in ("firmware", "audioFile"):
                        raise ValueError("Unknown asset")
                    src = read_file(source, ".elf" if name == "firmware" else ".wav", 32 << 20)
                    if src.name != p[name]:
                        raise ValueError("Asset filename mismatch")
                    dst = path.parent/src.name
                    if dst.exists():
                        if digest(src) != digest(dst):
                            raise ValueError(f"{src.name} already exists with different contents")
                    else:
                        with dst.open("xb") as out:
                            out.write(src.read_bytes())
            write_file(path, ".daisy", (json.dumps(p,indent=2)+"\n").encode())
            return True
        if op == "devices32":
            from live.monitor32 import devices
            return devices()
        if op == "devices":
            from live.devices import devices
            return devices()
        if op == "status":
            return self.status(req.get("compact", False))
        if op == "control":
            mark("control-received")
            batch = req["events"]
            if not isinstance(batch, list) or len(batch) > 64:
                raise ValueError("Send at most 64 controls at once")
            if not self.app.engine:
                raise ValueError("No running machine")
            commands = self.app.engine.commands
            # Desktop is the sole producer. Reject the whole batch if full,
            # rather than enqueueing an unknown prefix of encoder/switch edges.
            if commands.qsize() + len(batch) > commands.maxsize:
                raise ValueError("Control queue full. Batch refused, retry when ready.")
            for event in batch:
                if (not isinstance(event, dict) or not isinstance(event.get("id"), str)
                        or len(event["id"]) > 53 or type(event.get("value")) not in (int, float, bool)
                        or type(event["value"]) is int and abs(event["value"]) > 128
                        or not math.isfinite(event["value"])):
                    raise ValueError("Invalid hardware control")
            for event in batch:
                self.app.set(event["id"], event["value"])
            return True
        if op == "pause":
            if self.preview is None:
                raise ValueError("Only buffered sessions can pause")
            if self.app.stream is not None:
                self.app.monitor(paused=not self.paused)
            self.paused = not self.paused
            return self.status()
        if op == "monitor":
            options = {k: req[k] for k in ("gain", "volume", "dry") if k in req}
            if not options:
                raise ValueError("Choose gain, monitor level or dry blend")
            self.app.monitor(**options)
            return self.status(compact=True)
        if op == "mute":
            self.app.mute(req["muted"])
            return self.status()
        if op == "stop":
            self.close()
            return self.status()
        if op == "export":
            if not self.output:
                raise ValueError("Render before exporting")
            size = len(self.output)
            header = struct.pack("<4sI4s4sIHHIIHH4sI", b"RIFF",size+36,b"WAVE",b"fmt ",16,
                                 1,2,RATE,RATE*4,4,16,b"data",size)
            write_file(req["path"], ".wav",header+self.output)
            return True
        if op == "events":
            write_file(req["path"], ".json",json.dumps(self.take,indent=2).encode())
            return len(self.take)
        if op == "hex":
            elf = self.check(req)
            pos = int(req["offset"])
            with elf.open("rb") as stream:
                stream.seek(max(0,pos))
                return dict(hex=stream.read(256).hex(), size=elf.stat().st_size)
        if self.app.session:
            raise ValueError("Stop the machine first")
        if op == "image":
            mark("image-request")
            path = firmware(req["firmware"])
            mark("firmware-verified")
            info = self.app.load(path)
            mark("elf-inspected")
            self.image = path
            self.output = b""
            attempt = Attempt("inspect")
            attempt.step("arm-tool")
            try:
                result = dict(name=path.name, hash=info["sha256"], memory=self.app.layout())
            except (OSError, subprocess.SubprocessError) as exc:
                raise attempt.failure(exc, "ARM inspection failed", exitCode=getattr(exc, "returncode", None)) from exc
            from profiling.cpu import callback_address, functions
            result["memory"]["audio_callback"] = callback_address(functions(result["memory"]), None)
            if hasattr(sys,"daisy_runtime") and req["firmware"].startswith("example:"):
                result["originalHash"]=json.loads(path.with_suffix(".json").read_bytes())["originalHash"]
            return result
        if op == "audio":
            name = req["path"]
            if name == "demo":
                data = ((sys.daisy_runtime.parent / "resources/demo.pcm").read_bytes()
                        if hasattr(sys, "daisy_runtime") else stimulus())
                mark("audio-fixture")
            else:
                data = wav.read_pcm(read_file(name,".wav",32<<20), max_frames=RATE*120)
            if len(data) > RATE*4*120:
                raise ValueError("Select at most two minutes of 48 kHz stereo PCM16")
            self.source, self.output, self.cursor = data, b"", 0
            return len(data) if req.get("binary") else encode(data)
        if op in ("profile", "start", "render"):
            board = req.get("board", "seed2-dfm")
            if board not in ("seed3", "seed2-dfm"):
                raise ValueError("Unknown board")
            if board == "seed3":
                for part in validate(req["panel"]).values() if op != "profile" else ():
                    if any(part.get(k) in ("D31","D32","A12","A13") for k in ("pin","push","a","b")):
                        raise ValueError("Pin is unavailable on Seed3")
            self.app.board = board
        if op == "profile":
            return cold_profile(self.check(req), req.get("overhead"), self.workspace, board)
        if op == "render":
            return self.render(req)
        if op != "start":
            raise ValueError("Unsupported operation")
        if req.get("devices") is not None:
            raise ValueError("Confirm the selected endpoints through the desktop monitor controls")
        monitor = req.get("monitor")
        if monitor is not None and (not isinstance(monitor, dict) or monitor.get("consent") is not True):
            raise ValueError("Confirm audio endpoints before starting the monitor")
        duplex = monitor is not None and monitor.get("input_id") is not None
        capture = req.get("take_consent", False)
        if type(capture) is not bool or (capture and not duplex):
            raise ValueError("A processed take needs separate live session consent")
        if not duplex and not self.source:
            raise ValueError("Reload the project or import a WAV before streaming")
        if duplex and req.get("record"):
            raise ValueError("Disable automation recording before using an external input")
        policy = "manual" if duplex else req.get("policy", "manual")
        frames = req["frames"]
        lead, capacity = FileClock.plan(frames, req["blocks"], policy)
        if duplex:
            # Hold a bounded burst even for 32-frame ARM transfers. This is capacity, not lead.
            capacity = max(capacity, ((RATE // 4 + frames - 1)//frames)*frames)
        self.app.load(self.check(req),req["panel"])
        self.samples.clear()
        self.cursor, self.latency, self.speed, self.error = 0, None, None, None
        self.recording = bool(req.get("record"))
        try:
            self.app.start(frames=frames, prebuffer=lead, capacity=capacity,
                           adaptive=duplex, recording=self.recording, buffered=True,
                           native_live=duplex and monitor.get("api","reference") != "reference")
            mark("firmware-execution-confirmed")
            self.scope_deadline = 0 if req.get("binary") else math.inf
            if capture:
                self.capture = bytearray()
                self.output = b""
            if capture or not req.get("binary"):
                self.app.engine.tap = self.tap
            if not duplex:
                self.backpressure_waits = 0
                self.pacing_slip_s = 0.
                self.prefill_s = None
                self.preview = FileClock(self.app.engine, self.source, policy=policy,
                                         loop=req.get("loop", True), offset=req.get("offset", 0),
                                         tail=req.get("tail", 96))
            if monitor is not None:
                self.latency = self.app.open_monitor(monitor, self.preview)
            else:
                self.stop_feed.clear()
                self.thread = threading.Thread(target=self.feed, name="File clock", daemon=True)
                self.thread.start()
            return self.status()
        except BaseException:
            self.close()
            raise


def main():
    if not hasattr(sys,"daisy_data"):
        sys.daisy_data = OUT
    app = Desktop()
    output, sys.stdout = sys.stdout, sys.stderr
    # Test-only measurements record lengths, never firmware paths or samples.
    label=os.environ.get("DAISY_AUDIT_LABEL","")
    suffix="-"+label if label and label.replace("-","").isalnum() else ""
    meter = (OUT/f"desktop-ipc{suffix}.csv").open("w", buffering=1) if os.environ.get("DAISY_AUDIT") == "1" else None
    try:
        for line in sys.stdin:
            try:
                req = json.loads(line)
                if req.get("op") == "samples":
                    pcm = app.audio_packet(req.get("lane"))
                    output.buffer.write(struct.pack("<I", len(pcm)))
                    output.buffer.write(pcm)
                    output.buffer.flush()
                    if meter:
                        meter.write(f"{time.time_ns()//1000000},{len(line.encode())},{len(pcm)+4}\n")
                    continue
                result = app.dispatch(req)
                response = json.dumps(dict(result=result), allow_nan=False)
            except Exception as exc:
                response = json.dumps(dict(error=str(exc) or type(exc).__name__))
            print(response, file=output, flush=True)
            if meter:
                meter.write(f"{time.time_ns()//1000000},{len(line.encode())},{len(response)+1}\n")
    finally:
        if meter:
            meter.close()
        app.close()
        app.temp.cleanup()


if __name__ == "__main__":
    main()
