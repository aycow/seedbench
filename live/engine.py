"""One callback producer/consumer and one independent emulator worker."""
from array import array
from collections import deque
import queue
import threading
import time

RATE = 48000
SIZES = (64, 128, 256, 512, 1024, 2048, 4096)


class Ring:
    """SPSC PCM16 stereo ring. Publish cursor only after the entire copy."""
    def __init__(self, frames):
        self.capacity = frames
        self.data = memoryview(bytearray(frames*4))
        self.written = self.read = 0

    @property
    def used(self):
        return self.written - self.read

    @property
    def free(self):
        return self.capacity - self.used

    def put(self, data):
        frames, partial = divmod(len(data), 4)
        if partial or frames > self.free:
            return False
        start = (self.written % self.capacity)*4
        n = min(len(data), len(self.data)-start)
        self.data[start:start+n] = data if n == len(data) else data[:n]
        if n < len(data):
            self.data[:len(data)-n] = data[n:]
        self.written += frames
        return True

    def take(self, dest):
        frames, partial = divmod(len(dest), 4)
        if partial or frames > self.used:
            return False
        start = (self.read % self.capacity)*4
        n = min(len(dest), len(self.data)-start)
        dest[:n] = self.data[start:start+n]
        if n < len(dest):
            dest[n:] = self.data[:len(dest)-n]
        self.read += frames
        return True


def protect(data):
    # Applied exclusively on the worker after the emulated DAC. Peak < -20 dBFS.
    samples = array("h", data)
    for i, sample in enumerate(samples):
        samples[i] = int(sample * 0.099)
    return samples.tobytes()


class Engine:
    def __init__(self, board, frames=512, capacity=8192, prebuffer=2048, *, synthetic=False,
                 measure=None, adaptive=False, monitor=False):
        if (any(type(n) is not int for n in (frames, prebuffer, capacity))
                or frames not in SIZES or not frames <= prebuffer <= capacity <= RATE*10
                or capacity % frames or prebuffer % frames):
            raise ValueError("Use supported frames and whole-block prebuffer/capacity up to 10 s")
        self.board = board
        self.frames = frames
        self.prebuffer = prebuffer
        self.synthetic = synthetic
        self.measure = measure
        self.tap = None  # Optional pre-attenuation scope on the emulator worker.
        self.monitor = monitor
        self.health = {}
        self.last_progress = None
        self.adaptive = adaptive
        self.arrivals = [0]*(capacity//frames) if measure else None
        self.target = prebuffer
        self.input = Ring(capacity)
        self.output = Ring(capacity)
        self.silence = bytes(frames*4)
        self.muted = True
        self.primed = False
        self.stop_flag = threading.Event()
        # A sub-millisecond Event.wait can sleep a full scheduler tick
        # on Windows. Sleep only on the worker, never in the callback.
        self.idle_wait = time.sleep
        self.commands = queue.Queue(maxsize=128)
        self.error = self.command_error = None
        self.callbacks = self.silences = self.underruns = self.overruns = 0
        self.backend_input_overflows = self.backend_output_underflows = self.bad_sizes = 0
        self.produced = self.played = 0
        self.observations = {}
        self.in_peak = self.out_peak = 0
        self.service_ns = deque(maxlen=2048)
        self.thread = threading.Thread(target=self._work, name="Renode stream", daemon=True)

    def start(self):
        self.thread.start()

    def set(self, control, value):
        if (not isinstance(control, str) or len(control) > 53 or
                type(value) not in (bool, float, int) or
                (type(value) is int and abs(value) > 128)):
            raise ValueError("Invalid control or value")
        self.commands.put_nowait((control, value))

    def callback(self, source, dest):
        # No monitor, socket, disk, event wait, lock acquisition or DSP here.
        self.callbacks += 1
        if len(dest) != len(self.silence) or len(source) != len(dest):
            self.bad_sizes += 1
            dest[:] = bytes(len(dest))
            return
        if self.error or self.stop_flag.is_set():
            dest[:] = self.silence
            return
        self.out_peak = max(self.out_peak, self.output.used)
        if self.output.used >= self.target:
            self.primed = True
        if self.primed and self.output.take(dest):
            self.played += self.frames
            if self.muted:
                dest[:] = self.silence
        else:
            if self.primed:
                self.underruns += 1
                self.primed = False
                # Preserve the queued stream. A full refill on each glitch
                # permanently adds that delay to every subsequent sample.
                if self.adaptive:
                    self.target = min(self.prebuffer, self.frames*(1+min(2, self.underruns//3)))
            self.silences += 1
            dest[:] = self.silence
        if self.input.free < self.frames:
            self.overruns += 1
        else:
            if self.measure:
                self.arrivals[self.input.written//self.frames % len(self.arrivals)] = time.perf_counter_ns()
            self.input.put(source)
        self.in_peak = max(self.in_peak, self.input.used)

    def _work(self):
        data = bytearray(self.frames*4)
        dac = bytearray(len(data))
        exchange_into = getattr(self.board, "exchange_into", None)
        samples = memoryview(dac).cast("h")
        next_poll = 0
        next_health = 0
        try:
            while not self.stop_flag.is_set():
                for _ in range(16):
                    if self.commands.empty():
                        break
                    try:
                        self.board.schedule(*self.commands.get_nowait())
                    except (ValueError, TypeError) as exc:
                        self.command_error = str(exc)
                if self.output.free < self.frames or self.input.used < self.frames:
                    self.idle_wait(0.0003)
                    continue
                if self.measure:
                    arrival = self.arrivals[self.input.read//self.frames % len(self.arrivals)]
                self.input.take(data)
                start = time.perf_counter_ns()
                if exchange_into:
                    exchange_into(data, dac)
                else:
                    result = self.board.exchange(data)
                    if len(result) != len(data):
                        raise RuntimeError("Invalid DAC length")
                    dac[:] = result
                if self.tap:
                    self.tap(data, dac)
                if not self.synthetic:
                    for i, sample in enumerate(samples):
                        samples[i] = int(sample * 0.099)
                if not self.output.put(dac):
                    raise RuntimeError("Invalid DAC block or output ring invariant")
                self.produced += self.frames
                self.last_progress = time.perf_counter_ns()
                service = self.last_progress-start
                self.service_ns.append(service)
                if self.measure:
                    self.measure(self, arrival, start, service)
                if self.produced >= next_poll:
                    self.observations = self.board.outputs()
                    next_poll = self.produced + RATE//10
                if self.monitor and self.produced >= next_health:
                    state = self.board.session.health()
                    self.health = dict(state, memory=self.board.session.memory())
                    next_health = self.produced + RATE
                    if state["exception"] in (3, 4, 5, 6) or state["halted"]:
                        raise RuntimeError(f"CPU fault or halt at PC 0x{state['pc']:08x}")
        except Exception as exc:
            self.error = repr(exc)
            self.muted = True

    def telemetry(self):
        age = None if self.last_progress is None else (time.perf_counter_ns()-self.last_progress)/1e6
        return dict(callbacks=self.callbacks, rendered_frames=self.produced, played_frames=self.played,
                    input_frames=self.input.used, output_frames=self.output.used,
                    peak_input_frames=self.in_peak, peak_output_frames=self.out_peak,
                    input_overruns=self.overruns, output_underruns=self.underruns,
                    backend_input_overflows=self.backend_input_overflows,
                    backend_output_underflows=self.backend_output_underflows,
                    silent_blocks=self.silences, invalid_sizes=self.bad_sizes,
                    primed=self.primed, muted=self.muted, virtual_ns=self.board.session.now,
                    target_frames=self.target, worker_last_ns=self.service_ns[-1] if self.service_ns else None,
                    worker_peak_recent_ns=max(self.service_ns.copy(), default=None),
                    health=self.health, progress_age_ms=age, worker_alive=self.thread.is_alive(),
                    evicted_events=getattr(self.board, "evicted", 0),
                    controls=self.observations, command_error=self.command_error, error=self.error)

    def stop(self):
        self.muted = True
        self.stop_flag.set()
        if self.thread.is_alive():
            self.thread.join(timeout=5)
        if self.thread.is_alive():
            # Interrupt stalled transport only on the management thread.
            self.board.session.proc.terminate()
            self.thread.join(timeout=5)
            raise TimeoutError("Renode worker failed to stop within 5 s")
        if self.error:
            raise RuntimeError(self.error)


class PeripheralClock(Engine):
    """File-mode fallback for GPIO-only and late-starting applications.

    A wakeup advances one bounded virtual slice. Pausing the file clock
    stops wakeups. There are no synthetic DAC samples or audio callbacks.
    """
    def __init__(self, *args, **kwargs):
        self.peripheral_only = True
        self.tick = threading.Event()
        super().__init__(*args, **kwargs)

    def _work(self):
        try:
            while not self.stop_flag.is_set():
                if not self.tick.wait(0.05):
                    continue
                self.tick.clear()
                for _ in range(16):
                    try:
                        cmd = self.commands.get_nowait()
                    except queue.Empty:
                        break
                    try:
                        self.board.schedule(*cmd)
                    except (ValueError, TypeError) as exc:
                        self.command_error = str(exc)
                self.board.advance(round(self.frames*1e9/RATE))
                state = self.board.session.health()
                self.health = state
                self.last_progress = time.perf_counter_ns()
                self.observations = self.board.outputs()
                if state["halted"] or state["exception"] in (3, 4, 5, 6):
                    raise RuntimeError(f"CPU fault or halt at PC 0x{state['pc']:08x}")
                if state["slots"]:
                    self.board.session.align()
                    self.peripheral_only = False
                    return super()._work()
        except Exception as exc:
            self.error = repr(exc)
            self.muted = True

    def telemetry(self):
        return dict(super().telemetry(), peripheral_only=self.peripheral_only)
