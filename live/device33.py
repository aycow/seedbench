"""M33 Windows x64 native duplex transport. No automatic selection or stream.

The only Python worker operations during playback are pull and push. All device
callbacks, gain protection, timing and endpoint lifecycle run on a native thread.
The caller owns and joins its single worker before calling stop.
"""
import ctypes as C
import math
import os
from pathlib import Path
import sys
from threading import RLock

from .monitor32 import ROUTES, _endpoint_id, _settings, _OWNER
from .wasapi32 import _enumerator, _list, _call

API = ('shared', 'client3', 'exclusive')
_QUEUE = ('fault stopped transfer target low high capacity captured pulled produced submitted '
          'discarded pending peak input inflight output rejected repeated faded initial_silence '
          'recovery_silence underruns overruns recoveries recovering primed renders capture_calls '
          'last_capture_qpc last_pull_qpc last_push_qpc last_render_qpc service_ticks age_ticks '
          'max_age_ticks oldest_ticks padding presentation_ticks drift min_drift max_drift last_id '
          'spin_us wake_ticks max_wake_ticks wake_samples wake_p99_us wake_p999_us').split()
_HIST = 'capture_interval render_interval capture_jitter render_jitter age presentation'.split()
P, W, I, Q, F = C.c_void_p, C.c_wchar_p, C.c_int32, C.c_int64, C.c_float


class _Mix(C.Structure):
    _fields_ = [('muted', I), ('protect', I), ('volume', F), ('gain', F), ('dry', F)]


def _library():
    folder = Path(sys.daisy_runtime) if hasattr(sys, 'daisy_runtime') else Path(__file__).resolve().parents[1]/'out/m33'
    dll = C.CDLL(str((folder/'SeedAudio33.dll').resolve()), winmode=0x800)
    for name, restype, args in (
        ('names', C.c_char_p, []), ('queue_count', I, []), ('caps', I, [W, I, P, I]),
        ('create', P, [W, W, P, P]), ('start', I, [P]), ('stop', I, [P]),
        ('mix', I, [P, P]), ('pull', I, [P, P, I, I]), ('push', I, [P, P, I]),
        ('status', I, [P, P, I, P, I, P, I]), ('free', None, [P]),
    ):
        proc = getattr(dll, 'sb_' + name)
        proc.restype = restype
        proc.argtypes = args
    if dll.sb_queue_count() not in (43, len(_QUEUE)):
        raise OSError("Unexpected audio transport ABI")
    return dll


def _resolve(key, capture):
    if not _endpoint_id(key):
        raise ValueError("Choose both endpoints explicitly")
    with _enumerator() as (enum, ole):
        for endpoint, row in _list(enum, ole, capture):
            if key == row['id']:
                if row['inputs' if capture else 'outputs'] != 2:
                    raise ValueError('Use an explicitly selected two-channel device')
                p = P()
                _call(endpoint, 5, C.byref(p))
                try:
                    return C.wstring_at(p)
                finally:
                    ole.CoTaskMemFree(p)
    raise OSError("Selected audio device missing. Refresh and choose it again")


def _reason(hr, stage=0, queue=0):
    code = hr & 0xffffffff
    if queue:
        return {1: 'Input backlog exceeded the live limit. Choose a lighter image or offline render',
                2: 'Live audio sequence error. Stop and restart muted',
                3: 'Invalid live queue configuration',
                4: 'Live audio clock fault'}.get(queue, 'Audio queue fault')
    where = {1:'Input', 2:'Output', 3:'Render priming', 4:'Capture start',
             5:'Render start', 6:'Live monitoring'}.get(stage, 'Audio')
    detail = {
        0x80070005: "Check Windows audio permissions",
        0x800705B4: "Device clock stalled. Stop and reconnect",
        0x800401F5: "Audio queue fault",
        0x800401F6: "Large DC signal detected. Check the loaded firmware",
        0x800401F7: "Nonfinite audio detected",
        0x800401F8: "Choose a queue at least as long as the actual output period",
        0x88890004: "Device disconnected. Refresh and select both devices again",
        0x88890008: "48 kHz PCM16 unavailable in this mode. Try shared mode",
        0x8889000A: "Device busy. Try shared mode",
        0x8889000E: "Exclusive mode disabled. Choose shared",
        0x88890010: "Windows audio service unavailable",
        0x88890019: "Requested duration unsupported. Try the device default",
        0x8889001D: "Unaligned device period. Try the device default",
        0x88890020: "Unsupported period. Try the device default",
        0x88890026: "Device resources invalidated. Refresh and restart",
    }.get(code, "Unable to open or maintain stream. Check device and period")
    return f"{where} · {detail} (0x{code:08X})"


def capabilities(key, capture):
    """Explicit endpoint capability query. No stream initialization."""
    dll = _library()
    a = (Q*64)()
    status = dll.sb_caps(_resolve(key, capture), int(capture), a, len(a))
    if status < 0:
        raise OSError(_reason(status))
    def mode(i):
        return dict(zip(('hr', 'default', 'fundamental', 'min', 'max'), a[i:i+5]))
    result = dict(mix_rate=a[0], mix_channels=a[1], mix_bits=a[2], mix_tag=a[3],
                  default_100ns=a[4], minimum_100ns=a[5], client3_mix=mode(6),
                  client3_pcm48=mode(11), formats=[])
    i = 16
    for rate in (32000, 44100, 48000, 88200, 96000, 192000):
        for fmt in ('PCM16', 'PCM24', 'PCM32', 'Float32'):
            result['formats'].append(dict(rate=rate, encoding=fmt, shared_hr=a[i], exclusive_hr=a[i+1]))
            i += 2
    return result


def scheduling():
    def option(key, default):
        return os.environ.get('SEEDBENCH_M33_AUDIO_'+key, default).strip().lower()
    mmcss = option('MMCSS', 'pro')
    priority = option('PRIORITY', 'normal')
    if mmcss not in ('none','audio','pro') or priority not in ('normal','high'):
        raise ValueError('Invalid audio thread profile')
    ideal, pin = int(option('IDEAL', '-1')), int(option('PIN', '-1'))
    if not all(-1 <= n < min(64, os.cpu_count() or 1) for n in (ideal,pin)):
        raise ValueError('Invalid logical CPU in audio scheduling test')
    return dict(mmcss=mmcss, priority=priority, ideal=ideal, pin=pin)


class Session:
    """Single-use duplex session. Direct identity is a diagnostic route only."""

    def __init__(self, output_id, input_id, *, frames, target_frames, api='shared', period=0,
                 direct=False, routing='right', out_route='stereo', volume=.025, gain=1.,
                 dry=0., protect=True):
        if not _endpoint_id(input_id) or not _endpoint_id(output_id) or output_id == input_id:
            raise ValueError("Choose both endpoints explicitly")
        if type(direct) is not bool or api not in API or routing not in ROUTES or out_route not in ROUTES:
            raise ValueError("Invalid device mode or routing")
        if any(type(v) is not int for v in (frames, target_frames, period)) or not (
            32 <= frames <= 4096 and 1 <= target_frames <= 61440 and 0 <= period <= 8192
        ):
            raise ValueError("Invalid period, transfer size or target depth")
        self.output_id, self.input_id = output_id, input_id
        self.settings = _settings(volume=volume, gain=gain, dry=dry, protect=protect)
        self.api, self.direct, self.period = api, direct, period
        self.frames, self.target_frames = frames, target_frames
        self.options = scheduling()
        self.direct_policy = os.environ.get('SEEDBENCH_M33_DIRECT','elastic') if direct else None
        policy = (None,'raw','elastic','guard').index(self.direct_policy)
        self.cfg = (I*11)(API.index(api), period, frames, target_frames, policy,
                           ROUTES.index(routing), ROUTES.index(out_route),
                           ('none','audio','pro').index(self.options['mmcss']),
                           int(self.options['priority']=='high'), self.options['ideal'],self.options['pin'])
        self._lock = RLock()
        self._worker = RLock()
        self._used = False
        self._saved = None
        self._owner = False
        self._native = None
        self._dll = None
        self._pcm = (C.c_char*(frames*4))()

    def start(self):
        with self._lock:
            if self._used:
                raise RuntimeError('Open a fresh, muted session')
            if not _OWNER.acquire(False):
                raise RuntimeError("Another monitor owns the audio stream")
            self._owner = self._used = True
            try:
                dll = self._dll = _library()
                self._fields = dll.sb_names().decode('ascii').split()
                self._qcount = dll.sb_queue_count()
                self._native = dll.sb_create(_resolve(self.output_id,False), _resolve(self.input_id,True),
                                             self.cfg, C.byref(_Mix(**self.settings)))
                if not self._native:
                    raise OSError('Unable to allocate the bounded audio queue')
                hr = dll.sb_start(self._native)
                if hr < 0 or not self.active:
                    d,q,_ = self._snapshot()
                    raise OSError(_reason(hr or d['error'],d['stage'],q['fault']))
            except BaseException:
                self.stop()
                raise
            return self

    def set(self, **changes):
        with self._lock:
            cfg = _settings(**{**self.settings, **changes})
            if cfg['paused']:
                raise ValueError("Stop live audio before pausing")
            if not self._native or not self._dll.sb_mix(self._native, C.byref(_Mix(**cfg))):
                raise RuntimeError("Open a fresh muted stream")
            self.settings = cfg

    def pull(self, timeout_ms=30):
        if self.direct or type(timeout_ms) is not int or not 0 <= timeout_ms <= 1000:
            raise ValueError("Invalid worker operation")
        with self._worker:
            if not self._native:
                raise RuntimeError("Session closed")
            result = self._dll.sb_pull(self._native, self._pcm, self.frames, timeout_ms)
        if result < 0:
            raise RuntimeError(self.error or "Session stopped")
        return self._pcm.raw if result else None

    def push(self, pcm):
        if self.direct or type(pcm) not in (bytes,bytearray) or len(pcm)!=self.frames*4:
            raise ValueError("Invalid audio block")
        data = pcm if isinstance(pcm, bytes) else self._pcm.__class__.from_buffer(pcm)
        with self._worker:
            if not self._native:
                raise RuntimeError("Session closed")
            ok = self._dll.sb_push(self._native, data, self.frames)
        if not ok:
            raise RuntimeError(self.error or "Audio worker stream fault")
        return True

    def _snapshot(self, full=False):
        if self._saved:
            return self._saved
        if not self._native:
            return {}, {}, {}
        a,b = (Q*len(self._fields))(), (Q*self._qcount)()
        hist = (Q*(256*len(_HIST)))() if full else None
        if not self._dll.sb_status(self._native, a, len(a), b, len(b), hist, len(hist) if full else 0):
            raise OSError("Audio telemetry ABI mismatch")
        histograms = {name:hist[i*256:(i+1)*256] for i,name in enumerate(_HIST)} if full else {}
        return dict(zip(self._fields,a)),dict(zip(_QUEUE,b)),histograms

    def detail(self,full=True):
        with self._lock:
            d,q,h = self._snapshot(full)
            if not full:h={}
            return dict(device=d,queue=q,hist=h,bin_ms=.125,options=self.options,
                        api=self.api,period=self.period,target_frames=self.target_frames,
                        direct=self.direct,frames=self.frames,direct_policy=self.direct_policy)


    @property
    def error(self):
        with self._lock:
            d,q,_ = self._snapshot()
            if d and (d['error'] or q['fault']):
                return _reason(d['error'],d['stage'],q['fault'])
            return None

    @property
    def active(self):
        with self._lock:
            d,q,_ = self._snapshot()
            return bool(d and d['active'] and not q['fault'])

    @property
    def latency(self):
        with self._lock:
            d,_,_ = self._snapshot()
            return tuple(max(0,d.get(k,0))/1.e7 for k in ('capture_latency','render_latency'))

    def telemetry(self):
        with self._lock:
            d,q,_ = self._snapshot()
            if not d:
                return dict(monitor_active=False, monitor_muted=True, monitor_error=None)
            def ms(ticks):
                return ticks*1000/d['freq']
            pending = d['direct_pending'] if self.direct else q['pending']
            age = d['direct_age'] if self.direct else q['age_ticks']
            err = _reason(d['error'],d['stage'],q['fault']) if d['error'] or q['fault'] else None
            level = lambda key: min(d[key],32768)/32768
            values=dict(
                active=bool(d['active'] and not err), muted=bool(d['muted'] or not d['active'] or err),
                paused=False, error=err, api=self.api, direct=self.direct, frames=d['rendered'],
                capture_frames=d['captured'], capture_packets=d['capture_calls'],
                input_peak=level('input_peak'), output_peak=level('output_peak'),
                input_max=level('input_max'), output_max=level('output_max'),
                input_clips=d['input_clips'], output_clips=d['output_clips'], activity_blocks=d['activity'],
                underruns=q['underruns']+d['direct_gaps']+d['empty_padding'], overruns=q['overruns'],
                silence_frames=q['recovery_silence']+d['direct_silence'],
                first_packet_flags=d['first_flags'], discontinuities=d['discontinuities'],
                later_discontinuities=d['discontinuities']-(d['first_flags']&1),
                input_ms=d['capture_latency']/10000 if d['capture_latency']>=0 else None,
                output_ms=d['render_latency']/10000 if d['render_latency']>=0 else None,
                queue_ms=d['padding']/48, pending_frames=pending, capture_residual=q['input']%self.frames,
                pipeline_ms=(pending+d['padding'])/48, target_frames=self.target_frames,
                age_ms=ms(age), present_ms=ms(age)+d['padding']/48,
                device_cpu_pct=(d['dev_cpu_100ns']*1e-5*d['freq']/(d['render_last_qpc']-d['render_first_qpc'])
                                if d['render_last_qpc']-d['render_first_qpc'] >= d['freq'] else None),
                service_ms=ms(q['service_ticks']), oldest_ms=ms(q['oldest_ticks']),
                period_ms=d['render_period']/48, period_frames=d['render_period'],
                capture_period_frames=d['capture_period'], primed=bool(q['primed'] or d['direct_primed']),
                render_target=d['render_target'], recoveries=q['recoveries'], recovering=bool(q['recovering']),
                discarded=q['discarded']+d['direct_discarded'], faded=q['faded'], submitted=q['submitted']+d['direct_submitted'],
                source_rate=48000 if self.api=='exclusive' else d['capture_rate'],
                sink_rate=48000 if self.api=='exclusive' else d['render_rate'],
                conversion='WASAPI '+self.api+' · stereo PCM16 client · 48000 Hz',
                drift_frames=q['drift'], clock_delta_frames=q['drift'],
                clock_min_frames=q['min_drift'], clock_max_frames=q['max_drift'],
            )
            return {'monitor_'+k:v for k,v in values.items()}

    def stop(self):
        with self._lock:
            self.settings = dict(self.settings,muted=True)
            if self._native:
                if not self._dll.sb_stop(self._native):
                    raise OSError("Native audio timeout during close. The retained session remains muted")
                with self._worker:
                    self._saved = self._snapshot(True)
                    self._dll.sb_free(self._native)
                    self._native = None
            if self._owner:
                self._owner = False
                _OWNER.release()

    close = stop
