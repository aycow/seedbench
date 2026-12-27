"""Windows x64 shared-mode WASAPI. Enumerating never activates an audio client.

No registry writes, default endpoint fallback, loopback, or exclusive mode.
Every COM interface and stream stays on the thread that owns it.
"""
import ctypes as C
from contextlib import contextmanager, ExitStack
import hashlib
import struct
import sys
import uuid

Ptr, UInt, Ticks = C.c_void_p, C.c_uint32, C.c_int64
ref = C.byref


def _guid(value):
    return (C.c_uint8 * 16).from_buffer_copy(uuid.UUID(value).bytes_le)


def _check(hr):
    if hr < 0:
        reason = {
            0x80070005: "Access denied. Check Windows microphone permissions",
            0x88890004: "Device disconnected or its configuration changed",
            0x88890008: "Unsupported format. Choose a 48 kHz stereo endpoint",
            0x8889000A: "Endpoint in use by another application",
            0x88890010: "Windows audio service unavailable",
            0x88890026: "Endpoint resources invalidated",
        }.get(hr & 0xffffffff, "Windows audio device unavailable")
        raise OSError(f"{reason} (0x{hr & 0xffffffff:08X})")
    return hr


def _method(obj, slot, *types):
    table = C.cast(obj, C.POINTER(C.POINTER(Ptr))).contents
    return C.WINFUNCTYPE(C.c_int32, Ptr, *types)(table[slot])


def _call(obj, slot, *args):
    invoke = _method(obj, slot, *(UInt if isinstance(arg, int) else Ptr for arg in args))
    return _check(invoke(obj, *args))


def _owned(stack):
    obj = Ptr()
    stack.callback(lambda: obj and _method(obj, 2)(obj))
    return obj


@contextmanager
def _enumerator():
    if sys.platform != 'win32' or C.sizeof(Ptr) != 8:
        raise OSError("Windows x64 required for shared audio")
    ole = C.WinDLL('ole32', use_last_error=True)
    hr = ole.CoInitializeEx(None, 0)
    # RPC_E_CHANGED_MODE means the caller already owns another apartment.
    if hr != -2147417850:
        _check(hr)
    with ExitStack() as stack:
        if hr >= 0:
            stack.callback(ole.CoUninitialize)
        enum = _owned(stack)
        _check(ole.CoCreateInstance(ref(_guid('BCDE0395-E52F-467C-8E3D-C4579291692E')),
                                    None, 1, ref(_guid('A95664D2-9614-4F35-A746-DE8DB63617E6')),
                                    ref(enum)))
        yield enum, ole


def _property(ole, store, key, index):
    prop = struct.pack('<16sI', uuid.UUID(key).bytes_le, index)
    pv = (C.c_uint64 * 3)()  # PROPVARIANT on Win64
    try:
        _call(store, 5, prop, ref(pv))
        kind = pv[0] & 0xffff
        if kind == 31 and pv[1]:  # VT_LPWSTR
            return C.wstring_at(pv[1])
        if kind == 65 and pv[2] and 16 <= (pv[1] & 0xffffffff) <= 4096:  # VT_BLOB
            return C.string_at(pv[2], pv[1] & 0xffffffff)
    except OSError:
        return None
    finally:
        ole.PropVariantClear(ref(pv))


def _format(blob):
    if not isinstance(blob, bytes) or len(blob) < 16:
        return 0, 0, 'Unknown'
    tag, channels, rate, _, _, bits = struct.unpack_from('<HHIIHH', blob)
    if tag == 65534 and len(blob) >= 40:
        tag = struct.unpack_from('<I', blob, 24)[0]
    codec = {1: "PCM", 3: "float"}.get(tag, f"format {tag}")
    return channels, rate, f"{bits}-bit {codec}"


def _list(enum, ole, capture):
    with ExitStack() as stack:
        items = _owned(stack)
        _call(enum, 3, int(capture), 1, ref(items))  # DEVICE_STATE_ACTIVE
        n = UInt()
        _call(items, 3, ref(n))
        for i in range(n.value):
            with ExitStack() as row:
                endpoint = _owned(row)
                _call(items, 4, i, ref(endpoint))
                ident = Ptr()
                _call(endpoint, 5, ref(ident))
                row.callback(ole.CoTaskMemFree, ident)
                key = hashlib.sha256(C.wstring_at(ident).encode('utf8')).hexdigest()
                store = _owned(row)
                _call(endpoint, 4, 0, ref(store))  # STGM_READ
                devkey = "a45c254e-df1c-4efd-8020-67d146a850e0"
                name = _property(ole, store, devkey, 14)
                vendor = _property(ole, store, devkey, 13)
                fmt = _property(ole, store, "f19f064d-082c-4e27-bc73-6882a1bb8e4c", 0)
                channels, rate, encoding = _format(fmt)
                yield endpoint, dict(id=key, name=name or "Unnamed endpoint",
                                     manufacturer=vendor, api='WASAPI shared',
                                     inputs=channels if capture else 0,
                                     outputs=0 if capture else channels,
                                     default_rate=rate, format=encoding, period_ms=None)


def devices():
    """Only MMDevice metadata. No Activate, Initialize, Start or default device."""
    with _enumerator() as (enum, ole):
        return [row for capture in (False, True) for _, row in _list(enum, ole, capture)]



class Stream:
    """Private shared stream bound to an explicitly selected active MMDevice."""
    rate = 48000

    def __init__(self, stack, enum, ole, key, capture):
        self.client = _owned(stack)
        for endpoint, row in _list(enum, ole, capture):
            if key == row['id']:
                if not (row['inputs'] or row['outputs']):
                    raise OSError("Unknown endpoint format. Refresh the device list")
                self.endpoint = row
                _call(endpoint, 3, ref(_guid('1cb9ad4c-dbfa-4c32-b178-c2f568a703b2')),
                      23, None, ref(self.client))  # IMMDevice::Activate
                break
        else:
            raise OSError("Selected endpoint missing. Refresh and choose explicitly")
        self.capture = capture
        self.running = False
        fmt = struct.pack('<HHIIHHH', 1, 2, self.rate, self.rate * 4, 4, 16, 0)
        # AUTOCONVERTPCM | SRC_DEFAULT_QUALITY | NOPERSIST. No AUDIOCLIENT
        # loopback, exclusive mode, endpoint gain, or system device changes.
        initialize = _method(self.client, 3, UInt, UInt, Ticks, Ticks, Ptr, Ptr)
        _check(initialize(self.client, 0, 0x88080000, 400000, 0, fmt, None))
        size, latency, period, minimum = UInt(), Ticks(), Ticks(), Ticks()
        _call(self.client, 4, ref(size))
        _call(self.client, 5, ref(latency))
        _call(self.client, 9, ref(period), ref(minimum))
        self.size = size.value
        if not 1 <= self.size <= self.rate:
            raise OSError("Unexpected WASAPI endpoint size")
        self.latency_ms = latency.value / 10000
        self.period_ms = period.value / 10000
        self.minimum_ms = minimum.value / 10000
        self.target = min(self.size, max(1, round(self.period_ms * 96)))
        self.io = _owned(stack)
        iid = ('c8adbd64-e71e-48a0-a4de-185c395cd317' if capture
               else 'f294acfc-3146-4483-a7bf-addca7c260e2')
        _call(self.client, 14, ref(_guid(iid)), ref(self.io))
        self._padding = _method(self.client, 6, Ptr)
        if capture:
            self._get = _method(self.io, 3, Ptr, Ptr, Ptr, Ptr, Ptr)
            self._release = _method(self.io, 4, UInt)
            self._next = _method(self.io, 5, Ptr)
        else:
            self._get = _method(self.io, 3, UInt, Ptr)
            self._release = _method(self.io, 4, UInt, UInt)
        stack.callback(self.stop)

    def start(self):
        _call(self.client, 10)
        self.running = True

    def stop(self):
        if self.running:
            _call(self.client, 11)
            self.running = False

    def flush(self):
        self.stop()
        _call(self.client, 12)

    def padding(self):
        n = UInt()
        _check(self._padding(self.client, ref(n)))
        if n.value > self.size:
            raise OSError("Invalid WASAPI render padding")
        return n.value

    def write(self, pcm):
        n, rem = divmod(len(pcm), 4)
        if rem or not 0 < n <= self.size:
            raise ValueError("Invalid render block")
        data = Ptr()
        _check(self._get(self.io, n, ref(data)))
        flags = 2  # AUDCLNT_BUFFERFLAGS_SILENT on a failed copy
        try:
            if not data:
                raise OSError("Missing WASAPI render buffer")
            C.memmove(data, pcm, len(pcm))
            flags = 0
        finally:
            _check(self._release(self.io, n, flags))

    def packet(self):
        n, flags, data = UInt(), UInt(), Ptr()
        _check(self._next(self.io, ref(n)))
        if not n.value:
            return None
        hr = _check(self._get(self.io, ref(data), ref(n), ref(flags), None, None))
        if hr == 0x08890001:  # AUDCLNT_S_BUFFER_EMPTY
            return None
        try:
            if not 0 < n.value <= self.size:
                raise OSError("Invalid WASAPI capture size")
            if flags.value & 2:
                return bytes(n.value * 4), flags.value
            if not data:
                raise OSError("Missing WASAPI capture buffer")
            return C.string_at(data, n.value * 4), flags.value
        finally:
            _check(self._release(self.io, n.value))


@contextmanager
def endpoints(output_id, input_id):
    """Scope all COM references to one owner, also across partial-open failure."""
    with _enumerator() as (enum, ole), ExitStack() as stack:
        sink = Stream(stack, enum, ole, output_id, False)
        src = Stream(stack, enum, ole, input_id, True) if input_id is not None else None
        yield sink, src
