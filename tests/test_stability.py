from collections import deque
from io import BytesIO
from pathlib import Path
import struct
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest

from hardware.session import Session
from hardware.board import Board
from live.engine import Engine
from scripts.audit_stability import audit
from live.measurements import Timing, correlate


class StreamingTests(unittest.TestCase):
    def test_correlation_and_histogram(self):
        template = [1200, -4096, 500, -150, -108, 256]
        pulse = struct.pack("<6h", *template)
        self.assertEqual(correlate(template, bytes(100)+pulse+bytes(28)), (1.0, 25))
        self.assertIsNone(correlate(template, bytes(128)))
        self.assertIsNone(correlate(template, struct.pack("<6h", *[-v for v in template])))
        timing = Timing()
        self.assertIsNone(timing.report())
        for n in range(1, 101):
            timing.add(n*10000)
        r = timing.report()
        self.assertEqual([r[k] for k in ("p50", "p95", "p99", "max")], [.5, .95, .99, 1])

    def test_reused_buffers_and_partial_read(self):
        class Peer:
            def sendall(self, data):
                self.request = bytes(data)
                self.rx = BytesIO(b"abcd"*64+struct.pack("<Q", 55))

            def recv_into(self, view):
                return self.rx.readinto(view[:17])

        session = Session(".", "", "")
        session.sock = Peer()
        out = bytearray(256)
        session.exchange_into(bytes(256), out)
        first = session._rx
        session.exchange_into(bytearray(256), out)
        self.assertIs(session._rx, first)
        self.assertEqual(session.sock.request, struct.pack("<iiq", 6, 64, 0)+bytes(256))
        self.assertEqual((session.now, out), (55, b"abcd"*64))
        with self.assertRaises(ValueError):
            session.exchange_into(bytes(12), out)

    def test_log_bound_and_marker(self):
        with TemporaryDirectory() as folder:
            s = Session(folder, "", "")
            s.log = Path(folder)/"test.log"
            s.proc = SimpleNamespace(stdout=BytesIO(b"head"+bytes(500000)+b"SESSION_FINISHED"))
            s._drain()
            log = s.log.read_bytes()
            self.assertTrue(log.startswith(b"head") and log.endswith(b"SESSION_FINISHED"))
            self.assertLess(len(log), 330000)
            self.assertGreater(s.skipped_log_bytes, 0)

    def test_control_history_and_queue(self):
        session = SimpleNamespace(now=0, digital=lambda *args: None)
        b = Board(session, dict(version=1, controls=[dict(id="x", type="button", pin="D1")]))
        for _ in range(4100):
            b.schedule("x", True)
            b.apply()
        self.assertEqual((len(b.events), b.evicted), (4096, 4))
        with self.assertRaises(ValueError):
            b.save("unused.events.json")
        b.pending = [(0, 0, 1, False)]*65536
        with self.assertRaises(ValueError):
            b.schedule("x", False)
        b.pending.clear()
        b.recording = True
        b.events = deque([{}], maxlen=1)
        with self.assertRaises(ValueError):
            b.schedule("x", False)
        self.assertFalse(b.pending)

    def test_deadline_audit(self):
        t = dict(callbacks=375, error=None, invalid_sizes=0, input_overruns=0, output_underruns=0,
                 input_frames=0, output_frames=512, peak_input_frames=1024, peak_output_frames=512,
                 rendered_frames=192000, played_frames=191488, silent_blocks=1)
        data = dict(backend="synthetic", settings=dict(frames=512, seconds=4, blocks=2, label="unit"),
                    telemetry=t, registers=dict(instructions=2, slots=384000, rx_words=384000,
                                                tx_words=384001, overruns=0, underruns=0, rx_errors=0,
                                                tx_errors=0), mismatched_blocks=0, boot_instructions=1,
                    virtual_audio_s=4, impulses=14, missing=0,
                    occupancy_blocks=dict(input=[0, 374, 1], output=[375, 0, 0]),
                    markers=[dict(input_s=i*.256, lag_ms=13, correlation=1) for i in range(14)],
                    latency_ms=dict(samples=10, p50=13, p95=13, p99=13, max=13))
        self.assertTrue(audit(data, 15)["met_goal"])
        self.assertFalse(audit(data, 13)["met_goal"])
        t["output_underruns"] = 1
        self.assertFalse(audit(data)["met_goal"])
        t["rendered_frames"] -= 1
        with self.assertRaisesRegex(ValueError, "Input frame balance"):
            audit(data)

    def test_adaptive_recovery(self):
        e = Engine(None, 64, 1024, 256, adaptive=True)
        e.output.put(bytes(1024))
        out = bytearray(256)
        for _ in range(5):
            e.callback(bytes(256), out)
        self.assertEqual((e.target, e.underruns), (64, 1))
        e.output.put(bytes(256))
        e.callback(bytes(256), out)
        self.assertEqual(e.played, 320)
        self.assertEqual(e.service_ns.maxlen, 2048)
