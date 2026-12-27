"""Synthetic-only session boundary, consent and timeline regression tests."""
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
from desktop_host import Desktop
from live.engine import Engine
from live.monitor32 import Monitor


class SessionTests(unittest.TestCase):
    def test_take_requires_deliberate_live_request(self):
        desk = Desktop.__new__(Desktop)
        desk.capture = None
        desk.scope_deadline = 0
        desk.app = SimpleNamespace(engine=SimpleNamespace(muted=False))
        desk.tap(b"external", b"processed")
        self.assertIsNone(desk.capture)
        desk.capture = bytearray()
        desk.tap(b"external", b"processed")
        desk.app.engine.muted = True
        desk.tap(b"external", b"muted")
        self.assertEqual(desk.capture, b"processed")
        desk.app.engine.muted = False
        desk.capture = bytearray(120*48000*4-4)
        desk.tap(b"external", b"abcdmore")
        self.assertEqual(len(desk.capture), 120*48000*4)
        self.assertEqual(desk.capture[-4:], b"abcd")

    def test_realign_never_removes_an_audible_block(self):
        e = Engine(None, frames=64, prebuffer=128, capacity=512)
        m = Monitor(e, "0"*64, "1"*64)
        for sample in range(6):
            e.output.put(bytes([sample])*256)
        period = bytearray(256)
        e.muted = False
        m._trim_muted_backlog(period)
        self.assertEqual(e.output.used, 384)
        e.muted = True
        m._trim_muted_backlog(period)
        self.assertEqual(m.muted_realign_frames, 256)
        self.assertEqual(e.output.used, 128)
        self.assertEqual(e.output.read, e.played)
        self.assertEqual(period, bytes([3])*256)
        self.assertTrue(e.output.take(period))
        self.assertEqual(period, bytes([4])*256)

    def test_muted_file_keeps_history(self):
        e = Engine(None, frames=64, prebuffer=128, capacity=512)
        m = Monitor(e, "0"*64)
        self.assertTrue(e.output.put(bytes(256*4)))
        m._trim_muted_backlog(bytearray(256))
        self.assertEqual(e.output.used, 256)
        self.assertEqual(e.played, 0)
