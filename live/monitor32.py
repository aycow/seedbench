"""M32 audible monitor. Explicit device IDs, one COM owner and one emulator worker.

The firmware boundary is stereo PCM16LE at 48 kHz. Never use recorded or
estimated future samples in live mode. No capture file or retained waveform.
"""
from array import array
import math
import threading
import time

from .wasapi32 import devices, endpoints

ROUTES = ('stereo', 'left', 'right', 'mono', 'swap')
RATE = 48000
_OWNER = threading.Lock()


def _settings(muted=True, volume=.05, gain=1., dry=0., paused=False, protect=True):
    if not all(type(b) is bool for b in (muted, paused, protect)):
        raise ValueError("Monitor switches must be Boolean")
    for name, value, maximum in [('volume', volume, 1), ('gain', gain, 4), ('dry', dry, 1)]:
        if type(value) not in (int, float) or not math.isfinite(value) or not 0 <= value <= maximum:
            raise ValueError(f"Invalid {name}")
    return dict(muted=muted, paused=paused, gain=gain, volume=volume, dry=dry, protect=protect)


def _endpoint_id(k):
    return type(k) is str and len(k) == 64 and all(x in '0123456789abcdef' for x in k)


class Monitor:
    """A single-use endpoint session. Opening, unmuting and closing are separate.

    FileClock.consume(dest) may return aligned dry PCM. Live uses Engine.callback.
    The caller owns the emulator worker and must stop this stream before teardown.
    """
    def __init__(self, engine, output_id, input_id=None, *, routing='stereo', out_route='stereo',
                 gain=1., volume=.05, dry=0., protect=True):
        if not _endpoint_id(output_id) or (input_id is not None and not _endpoint_id(input_id)):
            raise ValueError("Explicit endpoint IDs required")
        if routing not in ROUTES or out_route not in ROUTES:
            raise ValueError("Unsupported channel mapping")
        if type(engine.frames) is not int or not 1 <= engine.frames <= 4096:
            raise ValueError("Invalid firmware exchange size")
        self.engine = engine
        self.output_id, self.input_id = output_id, input_id
        self.routing, self.out_route = routing, out_route
        self.settings = _settings(volume=volume, dry=dry, gain=gain, protect=protect)
        self.ready = threading.Event()
        self.halt = threading.Event()
        self.owner = threading.Thread(target=self._run, name='SeedBench WASAPI', daemon=True)
        self.epoch = 0
        self.error = None
        self.running = False
        self.in_ms = self.out_ms = self.period_ms = self.q_ms = 0.
        self.frames = self.captured = self.discontinuities = self.drift = 0
        self.first_packet_flags = self.capture_packets = self.last_discontinuity_frame = 0
        self.muted_realign_frames = 0
        self.under = self.over = self.underrun_silence = 0
        self.pending_frames = self.capture_residual = self.pipeline_ms = 0
        self.origin = None
        self.clock_delta = self.clock_min = self.clock_max = 0
        self.input_peak = self.output_peak = self.input_max = self.output_max = 0.
        self.input_clips = self.output_clips = self.activity = 0
        self.format = ""
        self.in_rate = self.out_rate = 0
        self._dc = [0., 0., 0., 0.]
        self._ceiling = 0.

    @property
    def active(self):
        return self.running and not self.halt.is_set() and self.error is None

    @property
    def latency(self):
        return self.in_ms / 1000, self.out_ms / 1000

    def start(self):
        if self.halt.is_set() or self.owner.ident is not None:
            raise RuntimeError("Start a fresh, muted session")
        if not _OWNER.acquire(False):
            raise RuntimeError("Another monitor owns the audio stream")
        try:
            self.owner.start()
        except BaseException:
            _OWNER.release()
            raise
        if not self.ready.wait(6) or not self.active:
            self.stop()
            raise RuntimeError(self.error or "Device startup timed out")
        return self

    def set(self, **changes):
        candidate = _settings(**{**self.settings, **changes})
        if not candidate['muted'] and not self.active:
            raise RuntimeError("Open the muted stream before enabling output")
        if candidate['paused'] and self.input_id is not None:
            raise ValueError("Stop live audio before pausing")
        old = self.settings
        self.settings = candidate
        if (candidate['muted'] and not old['muted']) or (candidate['paused'] and not old['paused']):
            self.epoch += 1

    def stop(self):
        self.halt.set()
        self.settings = dict(self.settings, muted=True)
        if self.owner.ident is not None:
            self.owner.join(4)
            if self.owner.is_alive():
                raise RuntimeError("Audio endpoint failed to close")

    close = stop

    def telemetry(self):
        values = dict(active=self.active, muted=self._silent(), error=self.error,
                      paused=self.settings['paused'], frames=self.frames,
                      input_peak=self.input_peak, output_peak=self.output_peak,
                      input_max=self.input_max, output_max=self.output_max,
                      input_clips=self.input_clips, output_clips=self.output_clips,
                      activity_blocks=self.activity, capture_frames=self.captured,
                      underruns=self.under, overruns=self.over,
                      discontinuities=self.discontinuities, silence_frames=self.underrun_silence,
                      capture_packets=self.capture_packets, first_packet_flags=self.first_packet_flags,
                      muted_realign_frames=self.muted_realign_frames,
                      last_discontinuity_frame=self.last_discontinuity_frame,
                      later_discontinuities=self.discontinuities - (self.first_packet_flags & 1),
                      queue_ms=self.q_ms, input_ms=self.in_ms, output_ms=self.out_ms,
                      pending_frames=self.pending_frames, capture_residual=self.capture_residual,
                      pipeline_ms=self.pipeline_ms, clock_delta_frames=self.clock_delta,
                      clock_min_frames=self.clock_min, clock_max_frames=self.clock_max,
                      period_ms=self.period_ms, drift_frames=self.drift, conversion=self.format,
                      source_rate=self.in_rate, sink_rate=self.out_rate)
        return {"monitor_" + k: v for k, v in values.items()}

    def _silent(self):
        e = self.engine
        return bool(not self.active or self.settings['muted'] or self.settings['paused']
                    or e.muted or e.error or e.stop_flag.is_set())

    def _trim_muted_backlog(self, wet):
        """Bound the extra delay of prior underruns only while explicitly muted.

        This endpoint is the sole consumer. Leave the configured lead queued,
        consume whole DAC blocks in order, and never skip virtual execution.
        No trimming once unmuted or during file playback.
        """
        e = self.engine
        while (self.input_id is not None and self.settings["muted"] and e.muted
               and hasattr(e, "prebuffer") and e.output.used >= e.prebuffer + e.frames
               and not e.error and not e.stop_flag.is_set()):
            if not e.output.take(wet):
                break
            e.played += e.frames
            self.muted_realign_frames += e.frames

    def _input(self, raw):
        route, gain = self.routing, self.settings['gain']
        samples = array('h', raw)
        peak = 0
        for i in range(0, len(samples), 2):
            a, b = samples[i], samples[i+1]
            if route == 'left':
                b = a
            elif route == 'right':
                a = b
            elif route == 'swap':
                a, b = b, a
            elif route == 'mono':
                a = b = (a + b) // 2
            maximum = max(abs(a), abs(b))
            if gain != 1:
                a, b = int(a * gain), int(b * gain)
                maximum = max(maximum, abs(a), abs(b))
            if maximum >= 32767:
                self.input_clips += 1
                a, b = max(-32768, min(32767, a)), max(-32768, min(32767, b))
            peak = max(peak, maximum)
            samples[i], samples[i+1] = a, b
        self.input_peak = min(peak, 32768) / 32768
        self.input_max = max(self.input_max, self.input_peak)
        self.activity += int(peak >= 104)  # at least one sample above -50 dBFS
        return samples.tobytes()

    def _mix(self, wet, dry):
        """Safety stage after firmware. A/B never modifies the emulated DAC."""
        if self._silent():
            self._dc[:] = [0.] * 4
            self._ceiling = self.output_peak = 0.
            return bytes(len(wet))
        cfg, route = self.settings, self.out_route
        fraction = cfg['dry']
        vol = cfg['volume']
        limit = 3276 if cfg['protect'] else 8191
        src = array('h', wet)
        reference = array('h', dry) if fraction and dry is not None else None
        if reference is not None and len(src) != len(reference):
            raise ValueError("Mismatched dry monitor block")
        peak = 0
        last_l, last_r, hp_l, hp_r = self._dc
        ramp = min(self._ceiling, vol)
        for i in range(0, len(src), 2):
            l, r = src[i], src[i+1]
            clipped = max(abs(l), abs(r)) >= 32767
            if fraction:
                if reference is None:
                    l = r = 0
                else:
                    l += (reference[i] - l) * fraction
                    r += (reference[i+1] - r) * fraction
            if route == 'mono':
                l = r = (l + r) * .5
            elif route == 'swap':
                l, r = r, l
            elif route == 'left':
                r = 0
            elif route == 'right':
                l = 0
            hp_l = l - last_l + .9987 * hp_l
            hp_r = r - last_r + .9987 * hp_r
            last_l, last_r = l, r
            ramp = min(vol, ramp + vol / 480)
            a, b = int(hp_l * ramp), int(hp_r * ramp)
            if max(abs(a), abs(b)) > limit:
                clipped = True
                a, b = max(-limit, min(limit, a)), max(-limit, min(limit, b))
            self.output_clips += clipped
            peak = max(peak, abs(a), abs(b))
            src[i], src[i+1] = a, b
        self._ceiling = ramp
        self._dc[:] = last_l, last_r, hp_l, hp_r
        self.output_peak = peak / 32768
        self.output_max = max(self.output_max, self.output_peak)
        return src.tobytes()

    def _run(self):
        try:
            with endpoints(self.output_id, self.input_id) as (sink, src):
                self._stream(sink, src)
        except Exception as exc:
            self.error = str(exc) or "Audio stream ended"
        finally:
            self.running = False
            self.halt.set()
            self._dc[:] = [0.] * 4
            _OWNER.release()
            self.ready.set()

    def _stream(self, sink, src):
        e = self.engine
        self.in_ms = src.latency_ms if src else 0.
        self.out_ms = sink.latency_ms
        self.period_ms = sink.period_ms
        self.in_rate = src.endpoint['default_rate'] if src else 0
        self.out_rate = sink.endpoint['default_rate']
        path = f"{self.in_rate} → " if src else ""
        self.format = f"WASAPI shared {path}48000 → {self.out_rate} Hz"
        capture, playback = bytearray(), bytearray()
        wet = bytearray(4 * e.frames)
        epoch = self.epoch
        if src:
            src.start()
        sink.write(bytes(sink.target * 4))
        sink.start()
        self.running = True
        self.ready.set()
        last_in = last_out = time.perf_counter()
        primed = False
        while not self.halt.is_set():
            if e.error or e.stop_flag.is_set():
                raise RuntimeError(e.error or "Firmware stopped")
            if self.epoch != epoch:
                epoch = self.epoch
                # Stop the endpoint before clearing queued pre-mute samples.
                sink.flush()
                playback[:] = bytes(len(playback))
                self._dc[:] = [0.] * 4
                self._ceiling = self.output_peak = 0.
                sink.write(bytes(sink.target * 4))
                sink.start()
                last_out = time.perf_counter()
            now = time.perf_counter()
            if src:
                for _ in range(8):
                    packet = src.packet()
                    if packet is None:
                        break
                    data, flags = packet
                    if not self.capture_packets:
                        self.first_packet_flags = flags
                    self.capture_packets += 1
                    if flags & 1:
                        self.last_discontinuity_frame = self.captured
                        self.discontinuities += 1
                    self.captured += len(data) // 4
                    last_in = now
                    capture.extend(data)
                if now - last_in > .75:
                    raise OSError("Capture clock stalled")
                if len(capture) > 4 * RATE // 4:
                    self.over += 1
                    raise OSError("Capture backlog exceeded 250 ms")
                while len(capture) >= len(wet):
                    raw = self._input(capture[:len(wet)])
                    del capture[:len(wet)]
                    before = e.overruns
                    self._trim_muted_backlog(wet)
                    e.callback(raw, wet)
                    if e.overruns != before:
                        self.over += 1
                        raise OSError("Firmware input overflow. Increase the host block size")
                    playback.extend(self._mix(wet, raw))
                    if len(playback) > 4 * (RATE // 8 + e.frames):
                        self.over += 1
                        raise OSError("Output clock fell behind capture. Check endpoint rates")
            padding = sink.padding()
            need = sink.target - padding
            if need > 0:
                if not padding:
                    self.under += 1
                count = need * 4
                if self.settings['paused']:
                    pcm = bytes(count)
                else:
                    if not src:
                        while len(playback) < count:
                            dry = e.consume(wet)
                            playback.extend(self._mix(wet, dry) if dry is not None else bytes(len(wet)))
                    elif not primed:
                        primed = len(playback) >= 4 * (sink.target + e.frames)
                    if src and (not primed or len(playback) < count):
                        if primed:
                            self.under += 1
                            self.underrun_silence += need
                            primed = False
                        pcm = bytes(count)
                    else:
                        pcm = bytes(playback[:count])
                        del playback[:count]
                if self._silent() or self.epoch != epoch:
                    pcm = bytes(count)
                sink.write(pcm)
                self.frames += need
                self.q_ms = (sink.target + len(playback) // 4) / 48
                if src and primed:
                    # The legacy drift_frames field is absolute inventory relative
                    # to a transfer. Compare against the first primed observation
                    # to show subsequent changes, including stalls/refills.
                    self.capture_residual = len(capture) // 4
                    self.drift = len(playback) // 4 + self.capture_residual - e.frames
                    if self.origin is None:
                        self.origin = self.drift
                    self.clock_delta = self.drift - self.origin
                    self.clock_min = min(self.clock_min, self.clock_delta)
                    self.clock_max = max(self.clock_max, self.clock_delta)
                    # A frame is pending across input, service and ready queues.
                    # Staging and sink target are separate. This is fill at the
                    # last write, not electrical round trip or audio clock skew.
                    if hasattr(e, "input"):
                        self.pending_frames = max(0, e.input.written - e.played)
                        self.pipeline_ms = self.q_ms + (self.pending_frames + self.capture_residual) / 48
                last_out = time.perf_counter()
            elif now - last_out > .75:
                raise OSError("Playback clock stalled")
            time.sleep(.001)
