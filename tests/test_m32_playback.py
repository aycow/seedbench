"""M32 playback safety and sequence tests. No device, VM or firmware operations."""
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
from desktop_host import Desktop
from live.controller import Controller
from live.engine import Engine, FileClock


class Endpoint:
    def __init__(self, consumer, output, capture, **kwargs):
        self.clock = consumer
        self.endpoint = (output, capture)
        self.active = False
        self.settings = {"muted": True}
        self.latency = (.01, .01)

    def start(self):
        self.active = True
        return self

    def set(self, **values):
        self.settings.update(values)

    def close(self):
        self.active = False

    def telemetry(self):
        return {"monitor_active": self.active, "monitor_muted": self.settings["muted"]}


class PlaybackTests(unittest.TestCase):
    clip = bytes(range(212))*5

    def load(self, *, policy="manual", n=32, blocks=4, **kwargs):
        lead, cap = FileClock.plan(n, blocks, policy)
        engine = Engine(None, n, cap, lead, synthetic=True)
        clock = FileClock(engine, self.clip, policy=policy, **kwargs)
        while clock.submit():
            pass
        engine.muted = False
        return engine, clock

    def render(self, engine):
        data = bytearray(4*engine.frames)
        while engine.input.take(data):
            self.assertTrue(engine.output.put(data))

    def test_safe_loop_and_audition(self):
        e, c = self.load(policy="safe", offset=218, n=2048)
        dry = bytearray()
        wet = bytearray()
        block = bytearray(e.frames*4)
        for _ in range(77):
            self.render(e)
            source = c.consume(block)
            self.assertIs(type(source), bytes)
            dry.extend(source)
            wet.extend(block)
        self.assertEqual(wet, dry)
        self.assertEqual(wet, (self.clip*1000)[218*4:218*4+len(wet)])
        self.assertEqual(e.input.written-e.played, 40960)
        self.assertEqual(c.missed, 0)

    def test_interactive_retirement_and_refill(self):
        e, c = self.load(policy="interactive", n=512)
        sent = bytearray()
        block = bytearray(e.frames*4)
        for i in range(650):
            if not 575 <= i <= 593:
                self.render(e)
            c.consume(block)
            if c.resuming:
                self.assertFalse(any(block))
            else:
                sent.extend(block)
            self.assertLessEqual(e.input.written-e.played, e.input.capacity)
        self.assertEqual(c.recoveries, 1)
        self.assertEqual(e.underruns, 1)
        self.assertGreater(c.missed, 0)
        self.assertLess(c.telemetry()["preview_minimum_ms"], 100)
        self.assertEqual(sent, (self.clip*1400)[:len(sent)])
        self.assertEqual(c.presented, len(sent)//4)

    def test_one_shot_padding_and_no_repetition(self):
        for tail in [0, 96, 48000]:
            e, c = self.load(loop=False, offset=247, tail=tail)
            data = bytearray(e.frames*4)
            wet = bytearray()
            e.muted = True
            self.render(e)
            self.assertIsNone(c.consume(data))
            self.assertEqual(c.presented, 0)
            e.muted = False
            while not c.ended and c.presented < 49000:
                self.render(e)
                c.consume(data)
                wet.extend(data)
            self.assertTrue(c.ended)
            self.assertEqual(wet, self.clip[247*4:] + bytes(len(wet)-72))
            self.assertLess(c.presented-tail-18, e.frames)
            self.assertEqual(e.input.written, c.presented)
            self.assertEqual(c.cursor, len(self.clip)//4)
            self.assertIsNone(c.consume(data))
            self.assertFalse(any(data))

    def test_muted_and_faulted_cannot_emit_dry_or_wet(self):
        e, c = self.load(n=64)
        self.render(e)
        for muted, error in [(True, None), (False, "fault")]:
            e.muted, e.error = muted, error
            data = bytearray(b"x"*256)
            self.assertIsNone(c.consume(data))
            self.assertFalse(any(data))

    def test_no_implicit_open_or_bad_policy(self):
        app = Controller(".", None)
        app.state, app.engine = "ready", Engine(None)
        for bad in [{}, {"consent": 1}, {"consent": True, "output_id": ""}]:
            with self.assertRaises(ValueError):
                app.open_monitor(bad)
        for bad in [dict(offset=-1), dict(loop=1), dict(offset=265), dict(tail=-1)]:
            with self.assertRaises(ValueError):
                FileClock(app.engine, self.clip, **bad)
        for bad in [(128, 0, "manual"), (32, 17, "safe"), (1, 2, "safe"), (32, 2, "invalid")]:
            with self.assertRaises(ValueError):
                FileClock.plan(*bad)

    def test_physical_interface_contract_without_opening_hardware(self):
        app = Controller(".", None)
        board = SimpleNamespace(exchange=bytes, outputs=lambda: {})
        app.state, app.engine = "ready", Engine(board, 64, 128, 128)
        clock = FileClock(app.engine, self.clip)
        app.engine.start()
        try:
            with patch.dict(sys.modules, {"live.monitor32": SimpleNamespace(Monitor=Endpoint)}):
                app.open_monitor(dict(output_id="mock", consent=True), clock)
            self.assertTrue(app.stream.settings["muted"])
            app.mute(False)
            dest = bytearray(256)
            self.assertEqual(app.stream.clock.consume(dest), self.clip[:256])
            self.assertEqual(dest, self.clip[:256])
            app.monitor(paused=True)
            self.assertTrue(app.stream.settings["paused"])
            app.mute(True)
            self.assertTrue(app.stream.settings["muted"])
            self.assertTrue(app.engine.muted)
        finally:
            app.engine.stop()

    def test_backpressure_rejects_whole_control_batch(self):
        engine = Engine(None)
        app = SimpleNamespace(engine=engine, set=engine.set)
        desktop = SimpleNamespace(app=app)
        for _ in range(engine.commands.maxsize-1):
            engine.set("rotary", 1)
        batch = [dict(id="foot", value=True), dict(id="foot", value=False)]
        with self.assertRaisesRegex(ValueError, "queue full"):
            Desktop.dispatch(desktop, dict(op="control", events=batch))
        self.assertEqual(engine.commands.qsize(), engine.commands.maxsize-1)


if __name__ == "__main__":
    unittest.main()
