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
              boot_ms=200, replay=None, recording=False, profile=False, timer=False, buffered=False,
              direct_audio=True, persistent=True, native_live=False):
        if not self.elf or self.session:
            raise RuntimeError("Expected a loaded, stopped image")
        if type(native_live) is not bool or (native_live and (profile or not buffered or not persistent or not direct_audio)):
            raise ValueError('Native live mode requires a fresh, unprofiled audio session')
        if type(boot_ms) is not int or not 1 <= boot_ms <= 10000:
            raise ValueError("Choose 1..10000 ms of boot time")
        if inspect(self.elf.read_bytes())["sha256"] != self.image_hash:
            raise ValueError("ELF changed since load, load it again explicitly")
        if any(type(v) is not bool for v in (direct_audio, buffered, persistent)):
            raise ValueError("Audio path must be selected explicitly")
        self.settings = dict(frames=frames, capacity=capacity, prebuffer=prebuffer,
                             adaptive=adaptive, boot_ms=boot_ms, replay=replay,
                             recording=recording, profile=profile, timer=timer,
                             buffered=buffered, direct_audio=direct_audio, persistent=persistent, native_live=native_live)
        self.fault = self.report = None
        self.state = "starting"
        self.last = {}
        try:
            t = time.monotonic()
            self.session = Session(self.root, self.renode, self.elf, profile=profile,
                                   workspace=self.workspace, board=self.board,
                                   stream_jit=bool(buffered and direct_audio and persistent and not profile),
                                   live_gc=bool(native_live and buffered and direct_audio and persistent and not profile)).__enter__()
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
            use_direct = bool(buffered and worker is Engine and direct_audio and not profile)
            if use_direct:
                self.session.audio_direct(True)
                if persistent:
                    self.session.stream_clock(True)
            self.engine = worker(board, frames, frames*16 if capacity is None else capacity,
                                 frames*4 if prebuffer is None else prebuffer,
                                 adaptive=adaptive, monitor=True)
            self.engine.fast_stream = bool(native_live and use_direct and self.session.fast_stream(True))
            self.engine.direct_audio = use_direct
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

    def open_monitor(self, selected, preview=None):
        """Explicit desktop route. No remembered choices, implicit endpoints or auto-unmute."""
        if self.state != "ready" or self.stream is not None or isinstance(self.engine, PeripheralClock):
            raise RuntimeError("Start a fresh, muted session with supported 48 kHz audio first")
        if not isinstance(selected, dict) or selected.get("consent") is not True:
            raise ValueError("Confirm the selected audio endpoints before starting")
        options = dict(selected)
        del options["consent"]
        output = options.pop("output_id", None)
        input_id = options.pop("input_id", None)
        if not isinstance(output, str) or not output or (input_id is not None and
                (not isinstance(input_id, str) or not input_id)):
            raise ValueError("Choose the exact audio endpoint")
        if (input_id is None) != (preview is not None):
            raise ValueError("Select an input only for live processing")
        api = options.pop('api', 'reference')
        if api not in ('reference','shared','client3','exclusive'):
            raise ValueError('Choose a supported Windows audio API')
        native = api != 'reference'
        if native and preview is not None:
            raise ValueError('Native duplex is only for Live instrument')
        if native:
            period = options.pop('period', 0)
            target = options.pop('target_frames', self.engine.prebuffer)
            if (type(period) is not int or not 0 <= period <= 4096 or
                    type(target) is not int or not self.engine.frames <= target <= 24576):
                raise ValueError('Invalid native period or queue target')
        if set(options) - {"routing", "out_route", "volume", "gain", "dry", "protect"}:
            raise ValueError("Unknown monitor option")
        if not self.engine.muted or self.engine.input.written or self.engine.produced:
            raise RuntimeError("Monitor must be attached before the first submitted sample")
        from live.monitor32 import Monitor
        # Preserve raw DAC for analysis. The separate endpoint applies final
        # protection to the selected dry/wet mix, including raw dry samples.
        self.engine.synthetic = True
        if preview is not None:
            preview.prepare()
        if native:
            from live.device33 import Session as Duplex
            stream = Duplex(output, input_id, frames=self.engine.frames, target_frames=target,
                            api=api, period=period, **options)
        else:
            stream = Monitor(preview or self.engine, output, input_id, **options)
        try:
            stream.start()
            if native:
                self.engine.target = target
                self.engine.native_baseline = self.engine.health['instructions']
                self.engine.native = stream
        except BaseException:
            stream.stop()
            raise
        self.stream = stream
        self.state = "streaming"
        return stream.latency

    def monitor(self, **options):
        if self.state != "streaming" or not hasattr(self.stream, "set"):
            raise ValueError("Start the monitor first")
        self.stream.set(**options)

    def set(self, control, value):
        if self.state not in ("ready", "streaming"):
            raise RuntimeError("No running machine")
        self.engine.set(control, value)

    def mute(self, muted=True):
        if type(muted) is not bool or self.state not in ("ready", "streaming"):
            raise ValueError("Mute requires a running machine and Boolean")
        if muted:
            self.engine.muted = True
        if hasattr(self.stream, "set"):
            self.monitor(muted=muted)
        self.engine.muted = muted

    def telemetry(self):
        if self.engine:
            e = self.engine
            try:
                lost_stream = self.stream is not None and not self.stream.active
            except Exception:
                # The backend may throw when the selected endpoint disappears.
                # Fail closed and require an explicit restart and device choice.
                lost_stream = True
            if e.error or e.bad_sizes or self.session.proc.poll() is not None or lost_stream:
                e.muted = True
                self.fault = e.error or getattr(self.stream, 'error', None) or "Host stream stopped, block size changed or emulator exited"
                self.state = "fault"
            self.last = dict(e.telemetry(), startup_s=self.launch_s, initialization_s=self.boot_s,
                             first_output_s=self.session.first_output_s)
        if hasattr(self.stream, "telemetry"):
            self.last["monitor"] = m = self.stream.telemetry()
            if self.engine and self.engine.native is not None:
                e = self.engine
                m['monitor_arm_instructions'] = max(0, e.health['instructions'] - e.native_baseline)
                m['monitor_free_collector'] = self.session.free_collector
                m['monitor_control_count'] = e.last_control[0] if e.last_control else 0
                m['monitor_control_ms'] = (e.last_control[2]-e.last_control[1])/1e6 if e.last_control else None
                m['monitor_service_ms'] = e.service_ns[-1]/1e6 if e.service_ns else None
                q = self.stream.detail(False)['queue']
                self.last.update(input_frames=q['input'], output_frames=q['output'],
                       played_frames=q['submitted'], primed=bool(q['primed']),
                       input_overruns=q['overruns'], output_underruns=q['underruns'],
                       callbacks=q['renders'], silent_blocks=q['recovery_silence']//e.frames)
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
                if engine and engine.native is not None:
                    # The native handle must outlive the ARM producer's last pull.
                    try:
                        self.stream.set(muted=True)
                    finally:
                        try:
                            engine.stop()
                        finally:
                            if not engine.thread.is_alive():
                                self.stream.stop()
                else:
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
                        monitor = self.last.get("monitor")
                        if engine.native is None:
                            self.last = engine.telemetry()
                        else:
                            self.last.update(worker_alive=False, muted=True)
                        if monitor is not None:
                            self.last["monitor"] = dict(monitor, monitor_active=False, monitor_muted=True)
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
