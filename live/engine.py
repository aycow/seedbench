"""One callback producer/consumer and one independent emulator worker."""
from array import array
from collections import deque
import queue
from itertools import count
import sys
import threading
import time

RATE = 48000
SIZES = (32, 64, 128, 256, 512, 1024, 2048, 4096)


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
    # Absolute timestamps share one host QPC timeline. Idle waits and control
    # scheduling accumulate across otherwise empty worker passes. Durations
    # below are disjoint; socket/GC samples are nested attribution only.
    timeline_fields = ("block", "loop_ns", "ready_ns", "start_ns", "dac_ns",
                       "converted_ns", "publish_ns", "measure_ns", "pins_ns",
                       "health_ns", "end_ns", "wait_ns", "commands_ns", "wait_count",
                       "last_control_id", "input_left", "output_ready", "thread_cpu_ns")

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
        self.direct_audio = False
        self.native = None  # Attached once to a fresh muted Engine.
        self.native_baseline = None
        self.service_probe = None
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
        self.command_ids = count(1)
        self.control_history = deque(maxlen=512)
        self.last_control = None
        self.timeline = deque(maxlen=512)
        self.incidents = deque(maxlen=128)
        self.phase = "startup"
        self.worker_cycles = 0
        self.service_ns = deque(maxlen=2048)
        self.iteration_ns = deque(maxlen=2048)
        self.thread = threading.Thread(target=self._work, name="Renode stream", daemon=True)

    def start(self):
        self.thread.start()

    def set(self, control, value):
        if (not isinstance(control, str) or len(control) > 53 or
                type(value) not in (bool, float, int) or
                (type(value) is int and abs(value) > 128)):
            raise ValueError("Invalid control or value")
        self.commands.put_nowait((control, value, next(self.command_ids), time.perf_counter_ns()))

    def _schedule(self, cmd):
        control, value, ident, submitted = cmd
        self.board.schedule(control, value)
        # Earliest possible frame at the command boundary. Firmware timing
        # and DMA delay can push the actual response to a later sample.
        self.last_control = (ident, submitted, time.perf_counter_ns(), self.produced)
        self.control_history.append(self.last_control)

    def callback(self, source, dest):
        # No monitor, socket, disk, event wait, lock acquisition or DSP here.
        self.callbacks += 1
        if len(dest) != len(self.silence) or len(source) != len(dest):
            self.bad_sizes += 1
            self.muted = True
            dest[:] = bytes(len(dest))
            return
        if self.error or self.stop_flag.is_set():
            dest[:] = self.silence
            return
        self.consume(dest)
        if self.input.free < self.frames:
            self.overruns += 1
        else:
            if self.measure:
                self.arrivals[self.input.written//self.frames % len(self.arrivals)] = time.perf_counter_ns()
            self.input.put(source)
        self.in_peak = max(self.in_peak, self.input.used)

    def consume(self, dest):
        """Consume one pre-sized PCM block, or report and mute starvation."""
        self.out_peak = max(self.out_peak, self.output.used)
        if self.output.used >= self.target:
            self.primed = True
        if self.primed and self.output.take(dest):
            self.played += self.frames
            if self.muted:
                dest[:] = self.silence
        else:
            if self.primed:
                self.incidents.append((time.perf_counter_ns(), self.played, self.output.used,
                                       self.produced, self.input.used, self.phase))
                self.underruns += 1
                self.primed = False
                # Preserve the queued stream. A full refill on each glitch
                # permanently adds that delay to every subsequent sample.
                if self.adaptive:
                    self.target = min(self.prebuffer, self.frames*(1+min(2, self.underruns//3)))
            self.silences += 1
            dest[:] = self.silence

    def _work(self):
        data = bytearray(self.frames*4)
        dac = bytearray(len(data))
        exchange_into = getattr(self.board, "exchange_into", None)
        samples = memoryview(dac).cast("h")
        mark = getattr(sys, "daisy_mark", lambda event: None)
        refresh = 0
        next_poll = 0
        next_health = 0
        stamp = time.perf_counter_ns
        wait_ns = command_ns = waits = 0
        cpu = time.thread_time_ns()
        loop = stamp()
        try:
            while not self.stop_flag.is_set():
                self.worker_cycles += 1
                self.phase = "commands"
                issuing = stamp()
                for _ in range(16):
                    if self.commands.empty():
                        break
                    try:
                        self._schedule(self.commands.get_nowait())
                        # A tenth of a virtual second can take many wall seconds.
                        # Read real GPIO after the command and the next two
                        # exchanges to cover block boundaries and ADC latency.
                        refresh = 3
                        mark("control-scheduled")
                    except (ValueError, TypeError) as exc:
                        self.command_error = str(exc)
                command_ns += stamp()-issuing
                live = self.native
                if live is not None:
                    self.phase = "native capture"
                    waiting = stamp()
                    raw = live.pull(timeout_ms=30)
                    waits += 1
                    wait_ns += stamp()-waiting
                    if self.stop_flag.is_set():
                        break
                    if raw is None:
                        continue
                    if len(raw) != len(data):
                        raise RuntimeError("Invalid native input transaction")
                    data[:] = raw
                elif self.output.free < self.frames or self.input.used < self.frames:
                    self.phase = "output full" if self.output.free < self.frames else "await input"
                    waiting = stamp()
                    self.idle_wait(0.0003)
                    wait_ns += stamp()-waiting
                    waits += 1
                    continue
                ready = stamp()
                self.phase = "input"
                if self.measure:
                    arrival = self.arrivals[self.input.read//self.frames % len(self.arrivals)]
                if live is None:
                    self.input.take(data)
                start = stamp()
                self.phase = 'ARM and IPC'
                if exchange_into:
                    exchange_into(data, dac)
                else:
                    result = self.board.exchange(data)
                    if len(result) != len(data):
                        raise RuntimeError("Invalid DAC length")
                    dac[:] = result
                rendered = stamp()
                self.phase = "conversion"
                if self.tap:
                    self.tap(data, dac)
                if not self.synthetic:
                    for i, sample in enumerate(samples):
                        samples[i] = int(sample * 0.099)
                converted = stamp()
                self.phase = 'publish'
                if live is not None:
                    if self.stop_flag.is_set():
                        break
                    live.push(dac)
                elif not self.output.put(dac):
                    raise RuntimeError("Invalid DAC block or output ring invariant")
                self.produced += self.frames
                self.last_progress = time.perf_counter_ns()
                service = self.last_progress-start
                self.service_ns.append(service)
                if self.service_probe is not None:
                    self.service_probe(service)
                self.phase = "measurement"
                if self.measure:
                    self.measure(self, arrival, start, service)
                measured = stamp()
                self.phase = "pins"
                if refresh or self.produced >= next_poll:
                    state = self.board.outputs()
                    if refresh:
                        refresh -= 1
                        mark("post-control-read")
                    signal = state.get("signal", {}).get("value") if isinstance(state, dict) and isinstance(state.get("signal"), dict) else None
                    if type(signal) is bool and signal != getattr(self, "_last_signal", None):
                        self._last_signal = signal
                        mark("gpio-high" if signal else "gpio-low")
                    self.observations = state
                    next_poll = self.produced + RATE//10
                pins = stamp()
                checked = pins
                if self.monitor and self.produced >= next_health:
                    self.phase = "health"
                    state = self.board.session.health()
                    checked = stamp()
                    self.phase = "memory"
                    self.health = dict(state, memory=self.board.session.memory())
                    next_health = self.produced + RATE
                    if state["exception"] in (3, 4, 5, 6) or state["halted"]:
                        raise RuntimeError(f"CPU fault or halt at PC 0x{state['pc']:08x}")
                end = stamp()
                spent = time.thread_time_ns()
                self.timeline.append((self.produced//self.frames, loop, ready, start, rendered,
                                      converted, self.last_progress, measured, pins, checked, end,
                                      wait_ns, command_ns, waits, self.last_control[0] if self.last_control else 0,
                                      self.input.used, self.output.used, spent-cpu))
                self.iteration_ns.append(end-loop)
                loop = end
                cpu = spent
                wait_ns = command_ns = waits = 0
            self.phase = "stopped"
        except Exception as exc:
            self.error = repr(exc)
            self.muted = True
            self.phase = "fault"
            if self.native is not None:
                try:
                    self.native.set(muted=True)
                except Exception:
                    pass

    def telemetry(self):
        age = None if self.last_progress is None else (time.perf_counter_ns()-self.last_progress)/1e6
        return dict(callbacks=self.callbacks, direct_audio=self.direct_audio, rendered_frames=self.produced, played_frames=self.played,
                    input_frames=self.input.used, output_frames=self.output.used,
                    peak_input_frames=self.in_peak, peak_output_frames=self.out_peak,
                    input_overruns=self.overruns, output_underruns=self.underruns,
                    backend_input_overflows=self.backend_input_overflows,
                    backend_output_underflows=self.backend_output_underflows,
                    silent_blocks=self.silences, invalid_sizes=self.bad_sizes,
                    primed=self.primed, muted=self.muted, virtual_ns=self.board.session.now,
                    target_frames=self.target, worker_last_ns=self.service_ns[-1] if self.service_ns else None,
                    worker_peak_recent_ns=max(self.service_ns.copy(), default=None),
                    iteration_last_ns=self.iteration_ns[-1] if self.iteration_ns else None,
                    iteration_peak_recent_ns=max(self.iteration_ns.copy(), default=None),
                    worker_phase=self.phase, worker_cycles=self.worker_cycles,
                    clock_held=getattr(self.board.session, "persistent_clock", False),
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
                        self._schedule(cmd)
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


class FileClock:
    """One forward-only file history, paced by an endpoint OR the test clock.

    A consumer tick commits the next input and consumes the next processed
    block. Lead includes queued, in-flight and completed ARM exchanges. No
    firmware state is restored or replayed when lead falls or input wraps.
    """

    @staticmethod
    def plan(frames, blocks, policy):
        if type(frames) is not int or frames not in SIZES or type(blocks) is not int or not 1 <= blocks <= 16:
            raise ValueError("Select a supported transfer and 1 to 16 blocks")
        if policy not in ("manual", "safe", "interactive"):
            raise ValueError("Choose manual, safe or interactive preview")
        # Reserve for cold translation. Retain the M31 manual settings verbatim.
        initial = {"manual": frames*blocks, "safe": 40960, "interactive": 24576}[policy]
        initial = max(initial, frames*blocks) if policy == "safe" else initial
        maximum = max(frames*16, initial, 40960 if policy == "interactive" else 0)
        return initial, maximum

    def __init__(self, engine, clip, *, policy="manual", loop=True, offset=0, tail=96):
        if not clip or len(clip) % 4 or not engine.muted:
            raise ValueError("Muted stereo file transport required")
        if type(loop) is not bool or type(offset) is not int or not 0 <= offset < len(clip)//4:
            raise ValueError("Choose loop on or off and a start frame inside the clip")
        if type(tail) is not int or not 0 <= tail <= RATE:
            raise ValueError("Choose 0 to 48000 drain frames")
        if policy not in ("manual", "safe", "interactive"):
            raise ValueError("Unknown file transport policy")
        self.policy = policy
        self.engine, self.clip = engine, memoryview(clip)
        self.loop, self.start = loop, offset
        self.end = None if loop else len(clip)//4 - offset + tail
        self.ended = False
        self._armed = loop
        self.output, self.stop_flag = engine.output, engine.stop_flag
        self.control_ms = self.control_id = None
        self._stable = self._renew = 0
        self._adjustments = 0
        self._minimum = engine.prebuffer
        self._opening = engine.prebuffer
        self.frames = n = engine.frames
        self.period = n / RATE
        self.block = memoryview(bytearray(n * 4))
        self.discard = bytearray(n * 4)
        self.dry = bytearray(n * 4)
        self.cursor = offset
        self.offset = offset * 4
        self.prefill = None
        self.recoveries = self.late = self.resyncs = self.recovery_blocks = 0
        self.peak_lateness = self.stall_time = 0.
        self.resuming = False
        self.missed = self.presented = 0
        self.engine.adaptive = False
        self.last_gap = None
        self.sample = None  # Optional file-only benchmark hook.

    @property
    def muted(self):
        return self.engine.muted

    @property
    def error(self):
        return self.engine.error

    def _input(self, offset, block):
        size = len(block)
        end = offset + size
        if end <= len(self.clip):
            return self.clip[offset:end]
        first = len(self.clip)-offset
        block[:first] = self.clip[offset:]
        if not self.loop:
            block[first:] = self.engine.silence[:size-first]
        else:
            # Include very short clips, including a one-frame repeated input.
            copied = min(size-first, len(self.clip))
            block[first:first+copied] = self.clip[:copied]
            total = first+copied
            while total < size:
                count = min(copied, size-total)
                block[total:total+count] = block[first:first+count]
                total += count
                copied += count
        return block

    def submit(self):
        e = self.engine
        if e.input.written - e.played + self.frames > e.prebuffer:
            return False
        # Final whole block contains zero input after EOF. Limit production as
        # well as presentation so a short one-shot cannot run ahead by seconds.
        if self.end is not None and e.input.written >= self.end:
            return False
        if not e.input.put(self._input(self.offset, self.block)):
            raise RuntimeError("Preview input credit invariant")
        e.in_peak = max(e.in_peak, e.input.used)
        end = self.offset + len(self.block)
        self.offset = end % len(self.clip) if self.loop else min(end, len(self.clip))
        return True

    def _refill(self):
        e = self.engine
        if self.end is not None:
            # An underrun near EOF must not wait for blocks beyond the drain.
            remaining = (self.end - e.played + self.frames - 1)//self.frames
            e.target = min(e.prebuffer, remaining * self.frames)

    def _adapt(self, available):
        e, n = self.engine, self.frames
        if self.policy != "interactive":
            return
        # Keep the opening reserve through the first four seconds. At a stable
        # cadence, retire credit gradually without skipping or duplicating PCM.
        # Recovery uses spare ring capacity, never a new firmware history.
        margin = max(2*n, 2048)
        if self.resuming or available <= n:
            self._stable = 0
            change = min(40960, e.input.capacity, e.prebuffer + max(4096, 2*n))
        elif available < margin or e.input.used > 2*n:
            self._stable = 0
            return
        else:
            self._stable += n
            if self._stable < RATE*4 or self.presented < self._renew:
                return
            self._renew = self.presented + max(2*n, 2048)
            change = max(max(2*n, (3072+n-1)//n*n), e.prebuffer-n)
        if change != e.prebuffer:
            e.prebuffer = e.target = change
            self._adjustments += 1
            self._minimum = min(self._minimum, change)

    def prepare(self, timeout=15.):
        """Before physical stream creation. No blocking waits in consume()."""
        e = self.engine
        start = time.perf_counter()
        self._refill()
        while e.output.used < e.target:
            if e.error or e.stop_flag.is_set() or time.perf_counter()-start >= timeout:
                raise RuntimeError(e.error or "Buffered file startup timed out")
            if not self.submit():
                time.sleep(.0005)
        self.prefill = time.perf_counter()-start

    def consume(self, dest):
        """Endpoint pulls one full wet period and the matching dry source."""
        if len(dest) != len(self.block):
            raise ValueError("Audio device transfer size changed")
        # A short one-shot must not finish while the user confirms unmute.
        if not self.muted:
            self._armed = True
        if not self._armed or self.ended or self.error or self.stop_flag.is_set():
            dest[:] = self.engine.silence
            return None
        before = self.cursor
        start = self.presented
        self.step(dest=dest)
        if self.presented == start or self.muted:
            return None
        # array('h', memoryview(...)) consumes individual bytes as samples.
        return bytes(self._input(before*4, self.dry))

    def step(self, late=0., dest=None):
        e = self.engine
        self._refill()
        if late >= self.period:
            self.late += int(late/self.period)
            self.resyncs += 1
        self.peak_lateness = max(self.peak_lateness, late)
        e.callbacks += 1
        before = e.played
        available = e.output.used
        if dest is None:
            dest = self.discard
        e.consume(dest)
        if e.played != before:
            self.presented += self.frames
            pos = self.start + self.presented
            self.cursor = pos % (len(self.clip)//4) if self.loop else min(pos, len(self.clip)//4)
            if self.end is not None and self.presented >= self.end:
                self.ended = True
                padding = self.presented - self.end
                if padding:
                    dest[-padding*4:] = e.silence[:padding*4]
            last = getattr(e, "last_control", None)
            if last and last[0] != self.control_id and self.presented > last[3]:
                self.control_id = last[0]
                self.control_ms = (time.perf_counter_ns()-last[1])/1e6
            if self.resuming:
                self.recoveries += 1
                self.resuming = False
            self._adapt(available)
            # A jump in reserve can add at most one extra block per tick.
            if self.submit() and self.policy == "interactive":
                self.submit()
        else:
            if not self.resuming:
                self.resuming = True
                self._adapt(available)
                self.last_gap = (e.callbacks, e.input.used, available)
            if self.policy == "interactive":
                self.submit()
            self.resuming = True
            self.recovery_blocks += 1
        self.missed = (self.late + self.recovery_blocks)*self.frames
        if self.sample:
            self.sample(self, late, available)

    def run(self, stop, paused):
        e = self.engine
        began = time.perf_counter()
        due = None
        while not stop.is_set() and not e.error and not e.stop_flag.is_set():
            if self.ended:
                return
            if paused():
                if self.prefill is None:
                    began = time.perf_counter()
                due = None
                stop.wait(.015)
                continue
            if getattr(e, "peripheral_only", False):
                e.tick.set()
                stop.wait(self.period)
                began = time.perf_counter()
                continue
            if self.prefill is None:
                if self.submit():
                    continue
                self._refill()
                if e.output.used < e.target:
                    time.sleep(.0005)
                    continue
                self.prefill = time.perf_counter()-began
            t = time.perf_counter()
            if due is None:
                due = t
            if t < due:
                # Python 3.11+ on Windows uses a high-resolution waitable
                # timer for sleep. Keep a short stop bound for large blocks.
                time.sleep(min(.012, due-t))
                continue
            late = t-due
            if late >= self.period:
                # Skip whole deadlines, retaining fractional phase. A late
                # callback must never silently establish a slower file clock.
                skipped = int(late/self.period)*self.period
                self.stall_time += skipped
                due += skipped
            self.step(late)
            due += self.period

    def telemetry(self):
        e = self.engine
        total = self.presented+self.missed
        return dict(ended=self.ended, cursor=self.cursor, preview_policy=self.policy,
                    preview_presented_frames=self.presented,
                    preview_recovery_frames=self.recovery_blocks*self.frames,
                    preview_adjustments=self._adjustments,
                    preview_opening_ms=self._opening*1000/RATE,
                    preview_minimum_ms=self._minimum*1000/RATE,
                    preview_control_ms=self.control_ms,
                    preview_control_id=self.control_id,
                    preview_missed_frames=self.missed,
                    preview_late_callbacks=self.late,
                    preview_resyncs=self.resyncs,
                    preview_recoveries=self.recoveries,
                    preview_refilling=self.resuming,
                    preview_rate_x=self.presented/total if total else None,
                    preview_peak_late_ms=self.peak_lateness*1000,
                    preview_prefill_s=self.prefill,
                    preview_headroom_ms=e.output.used*1000/RATE,
                    preview_lead_ms=e.prebuffer*1000/RATE,
                    preview_last_gap=self.last_gap,
                    file_prefill_s=self.prefill, file_pacing_slip_s=self.stall_time)
