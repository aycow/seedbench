"""Hardware-free tests for the exact Windows stream boundary and safety stage."""
from collections import deque
from contextlib import contextmanager
import struct
import threading
import time
from unittest import TestCase, mock
from live import monitor32 as m
from live.wasapi32 import _check, _format


class File:
    frames = 128
    muted = False
    error = None
    overruns = 0

    def __init__(self):
        self.stop_flag = threading.Event()
        self.count = 0

    def consume(self, dest):
        self.count += 1
        dest[:] = struct.pack('<hh', 24000, -24000) * self.frames
        return bytes(len(dest))


class Wire(File):
    def callback(self, source, dest):
        self.count += 1
        self.recent = source
        dest[:] = source


class Fake:
    """Deliberately irregular packet sizes. No Windows API calls."""
    target = 192
    latency_ms = 10.
    period_ms = 2.
    endpoint = dict(default_rate=48000)

    def __init__(self):
        self.writes = deque(maxlen=64)
        self.disconnected = False
        self.calls = self.resets = 0

    def write(self, pcm):
        self.writes.append(pcm)

    def padding(self):
        if self.disconnected:
            _check(-2004287484)
        return 96

    def packet(self):
        self.calls += 1
        if self.calls % 2:
            return struct.pack('<hh', 12000, -16000) * 96, 0
        return None

    def start(self):
        pass

    def flush(self):
        self.resets += 1
        self.writes.clear()


class TestMonitor(TestCase):
    def setUp(self):
        self.input = Fake()
        self.output = Fake()
        self.file = File()

        @contextmanager
        def endpoints(k, i):
            yield self.output, self.input if i else None

        patch = mock.patch.object(m, 'endpoints', endpoints)
        patch.start()
        self.addCleanup(patch.stop)

    def session(self, engine=None, live=False, **opts):
        s = m.Monitor(engine or self.file, '0' * 64, '1' * 64 if live else None, **opts)
        self.addCleanup(s.close)
        return s

    def wait(self, fn):
        limit = time.monotonic() + 2.
        while not fn() and time.monotonic() < limit:
            time.sleep(.002)
        self.assertTrue(fn())

    def test_open_muted_unmute_pause_resume_stop(self):
        s = self.session().start()
        self.wait(lambda: self.file.count > 3)
        self.assertFalse(any(map(any, list(self.output.writes))))
        s.set(muted=False)
        self.wait(lambda: any(map(any, list(self.output.writes))))
        s.set(paused=True)
        self.wait(lambda: self.output.resets == 1)
        n = self.file.count
        time.sleep(.02)
        self.assertEqual(n, self.file.count)
        self.assertFalse(any(map(any, list(self.output.writes))))
        s.set(paused=False)
        self.wait(lambda: self.file.count > n)
        s.set(muted=True)
        self.wait(lambda: self.output.resets == 2)
        s.stop()
        self.assertFalse(s.active)
        with self.assertRaises(RuntimeError):
            s.set(muted=False)

    def test_duplex_right_only(self):
        e = Wire()
        s = self.session(e, True, routing='right').start()
        self.wait(lambda: e.count > 5)
        self.assertEqual(e.recent, struct.pack('<hh', -16000, -16000) * e.frames)
        self.assertEqual(s.input_max, 16000/32768)
        self.assertEqual(s.output_max, 0)
        s.set(muted=False)
        self.wait(lambda: s.output_max > 0)
        self.assertLessEqual(s.output_max, .1)

    def test_stale_fault_and_owner(self):
        s = self.session().start()
        with self.assertRaises(RuntimeError):
            self.session().start()
        self.output.disconnected = True
        self.wait(lambda: not s.active)
        self.assertIn('0x88890004', s.error)
        self.assertTrue(s.telemetry()['monitor_muted'])

    def test_nonfinite_rejected(self):
        for val in [float('nan'), float('inf'), -1., 1.1]:
            with self.assertRaises(ValueError):
                self.session(volume=val)
        with self.assertRaises(ValueError):
            m.Monitor(self.file, None)
        with self.assertRaises(ValueError):
            self.session(routing='unknown')
        with self.assertRaises(RuntimeError):
            self.session().set(muted=False)

    def test_input_mapping_clip_and_output_protection(self):
        src = struct.pack('<hh', 10000, -20000)
        for key, values in [('left', (10000,10000)), ('right', (-20000,-20000)),
                            ('mono', (-5000,-5000)), ('stereo', (10000,-20000)),
                            ('swap', (-20000,10000))]:
            s = self.session(routing=key, volume=1.)
            self.assertEqual(s._input(src), struct.pack('<hh', *values))
        s = self.session(volume=1.)
        s.running = True
        s.set(muted=False, gain=4.)
        self.assertEqual(s._input(src), struct.pack('<hh', 32767,-32768))
        self.assertTrue(s.input_clips)
        wet = src * 4096
        self.assertLessEqual(max(map(abs, memoryview(s._mix(wet, None)).cast('h'))), 3276)
        self.assertTrue(s.output_clips)
        self.assertEqual(wet, src * 4096)
        self.assertLess(max(map(abs, memoryview(s._mix(wet, None)).cast('h'))), 110)
        s.set(muted=True)
        self.assertFalse(any(s._mix(wet, None)))

    def test_dry_comparison_and_fault_mute(self):
        s = self.session()
        s.running = True
        s.set(muted=False, dry=1.)
        wet = struct.pack('<hh', 20000, -20000)*256
        self.assertFalse(any(s._mix(wet, bytes(len(wet)))))
        self.assertTrue(any(s._mix(bytes(len(wet)), wet)))
        self.file.error = 'worker fault'
        self.assertFalse(any(s._mix(wet, wet)))

    def test_device_properties(self):
        self.assertEqual(_format(struct.pack('<HHIIHH', 1, 2, 48000, 192000, 4, 16)),
                         (2, 48000, '16-bit PCM'))
        self.assertEqual(_format(None), (0, 0, 'Unknown'))
        with self.assertRaisesRegex(OSError, 'permission'):
            _check(-2147024891)
