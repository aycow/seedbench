"""Single-owner lifecycle API. Management calls may block. Audio callbacks never call them."""
from pathlib import Path
import time

from hardware.board import Board, validate
from hardware.session import Session
from hardware.startup import StartupError
from live.engine import Engine, PeripheralClock
from scripts.check_elf import inspect


class Controller:
    def __init__(self, root, renode, workspace=None, board="seed2-dfm"):
        self.board = board
        self.workspace = workspace
        self.root, self.renode = Path(root), renode
        self.elf = self.engine = self.stream = self.session = None
        self.state = "empty"
        self.fault = self.report = None
        self.settings = {}
        self.last = {}

    def load(self, elf, config=None):
        if self.session:
            raise RuntimeError("Stop the current image before loading")
        path = Path(elf).resolve()
        info = inspect(path.read_bytes())
        panel = dict(version=1, controls=[]) if config is None else config
        validate(panel)
        self.elf, self.config = path, panel
        self.image_hash = info["sha256"]
        self.state = "loaded"
        self.fault = self.report = None
        self.last, self.settings = {}, {}
        return info

    def layout(self, map_path=None):
        from profiling.memory import analyze
        if not self.elf:
            raise RuntimeError("Load an image first")
        return analyze(self.elf, Path(map_path) if map_path else None)

    def start(self, *, frames=512, capacity=None, prebuffer=None, adaptive=False,
              boot_ms=200, replay=None, recording=False, profile=False, timer=False, buffered=False):
        if not self.elf or self.session:
            raise RuntimeError("Expected a loaded, stopped image")
        if type(boot_ms) is not int or not 1 <= boot_ms <= 10000:
            raise ValueError("Choose 1..10000 ms of boot time")
        if inspect(self.elf.read_bytes())["sha256"] != self.image_hash:
            raise ValueError("ELF changed since load, load it again explicitly")
        self.settings = dict(frames=frames, capacity=capacity, prebuffer=prebuffer,
                             adaptive=adaptive, boot_ms=boot_ms, replay=replay,
                             recording=recording, profile=profile, timer=timer)
        self.fault = self.report = None
        self.state = "starting"
        self.last = {}
        try:
            t = time.monotonic()
            self.session = Session(self.root, self.renode, self.elf, profile=profile,
                                   workspace=self.workspace, board=self.board).__enter__()
            self.launch_s = time.monotonic()-t
            board = Board(self.session, self.config, recording=recording)
            if replay is not None:
                board.replay(replay)
            t = time.monotonic()
            initial = self.session.health()["instructions"]
            board.advance(boot_ms*1_000_000)
            self.session.attempt.step("first-execution")
            if self.session.health()["instructions"] <= initial:
                raise StartupError("CPU did not advance")
            worker = Engine
            if buffered:
                if not self.session.wait_for_audio(board, 500_000_000):
                    worker = PeripheralClock
            else:
                self.session.align()
            self.boot_s = time.monotonic()-t
            if timer:
                self.session.request_timer()
            self.engine = worker(board, frames, frames*16 if capacity is None else capacity,
                                 frames*4 if prebuffer is None else prebuffer,
                                 adaptive=adaptive, monitor=True)
            self.engine.health = dict(self.session.health(), memory=self.session.memory())
            self.engine.observations = board.outputs()
            self.engine.start()
            first = self.session.first_output_s
            self.session.attempt.save("running", instructions=self.engine.health["instructions"],
                                      slots=self.engine.health["slots"],
                                      firstOutputMs=round(first*1000,2) if first is not None else None)
            self.state = "ready"
            return self.telemetry()
        except BaseException as exc:
            self.fault = repr(exc)
            startup = self.session.attempt if self.session else None
            code = self.session.proc.poll() if self.session and self.session.proc else None
            self.stop()
            if startup and isinstance(exc, Exception):
                raise startup.failure(exc, "firmware start failed", exitCode=code, cleanup="stop requested") from exc
            raise

    def open_devices(self, input_id, output_id):
        # Only an explicit application request reaches the physical adapter.
        if self.state != "ready" or self.stream is not None or isinstance(self.engine, PeripheralClock):
            raise RuntimeError("Start a fresh, muted session first")
        if any(type(n) is not int or n < 0 for n in (input_id, output_id)):
            raise ValueError("Two nonnegative device IDs required")
        from live.devices import duplex
        self.engine.muted = True
        stream = duplex(self.engine, input_id, output_id)
        try:
            stream.start()
        except BaseException:
            stream.close()
            raise
        self.stream = stream
        self.state = "streaming"
        return stream.latency

    def set(self, control, value):
        if self.state not in ("ready", "streaming"):
            raise RuntimeError("No running machine")
        self.engine.set(control, value)

    def mute(self, muted=True):
        if type(muted) is not bool or self.state not in ("ready", "streaming"):
            raise ValueError("Mute requires a running machine and Boolean")
        self.engine.muted = muted

    def telemetry(self):
        if self.engine:
            e = self.engine
            if e.error or e.bad_sizes or self.session.proc.poll() is not None or (
                    self.stream is not None and not self.stream.active):
                e.muted = True
                self.fault = e.error or "Host stream stopped, block size changed or emulator exited"
                self.state = "fault"
            self.last = dict(e.telemetry(), startup_s=self.launch_s, initialization_s=self.boot_s,
                             first_output_s=self.session.first_output_s)
        return dict(self.last, state=self.state, fault=self.fault)

    def stop(self, record_path=None):
        engine, session = self.engine, self.session
        if not session:
            if self.fault:
                self.state = "fault"
            return
        self.state = "stopping"
        if engine:
            engine.muted = True
        try:
            if self.stream is not None:
                self.stream.close()
        except Exception as exc:
            self.fault = repr(exc)
        finally:
            self.stream = None
            try:
                if engine:
                    engine.stop()
            except Exception as exc:
                self.fault = repr(exc)
            finally:
                self.engine = self.session = None
                try:
                    session.close(abort=bool(self.fault))
                    if engine:
                        self.last = engine.telemetry()
                        if record_path is not None:
                            engine.board.save(record_path)
                    if not self.fault and session.profile:
                        self.report = session.profile_report()
                except Exception as exc:
                    self.fault = repr(exc)
                self.state = "fault" if self.fault else "stopped"

    def restart(self):
        self.stop()
        # Restart is explicit. Never reopen devices or restore an unmuted state.
        return self.start(**self.settings)

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.stop()
