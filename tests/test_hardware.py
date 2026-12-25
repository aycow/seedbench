import json
from pathlib import Path
import unittest
from hardware.board import Board, validate
from hardware.seed2 import line, PORTS, CHANNELS, ANALOG

ROOT = Path(__file__).resolve().parents[1]


class HardwareTests(unittest.TestCase):
    def test_replay_and_value_validation(self):
        from types import SimpleNamespace
        board = Board(SimpleNamespace(now=0, analog=lambda *args: None), dict(
            version=1, controls=[dict(id="a", type="adc", pin="A7"),
                                 dict(id="b", type="output", pin="D7")]))
        for bad in (False, 1.1, -1, "1", float("nan")):
            with self.assertRaises(ValueError):
                board.schedule("a", bad)
        with self.assertRaises(ValueError):
            board.schedule("b", False)
        for time in (None, -1, True, "now"):
            with self.assertRaises(ValueError):
                board.replay([dict(control="a", value=1, at_ns=time)])
        for bad in (-1, True, 1.2):
            with self.assertRaises(ValueError):
                board.advance(bad)
        self.assertFalse(board.events)

    def test_pins(self):
        self.assertEqual(len(set(PORTS)), 33)
        self.assertEqual(len(set(CHANNELS)), 14)
        for i, alias in enumerate(ANALOG):
            self.assertEqual(line("A"+str(i)), line("D"+str(alias)))
        self.assertEqual(line("LED"), 39)

    def test_rejections(self):
        cfg = json.loads((ROOT/"hardware/example.json").read_text())
        for item in [dict(id="gain", type="led", pin="D11"), dict(id="x", type="input", pin="D15"),
                     dict(id="x", type="adc", pin="D0"), dict(id="x", type="pot", pin="A2", initial=2),
                     dict(id="x", type="toggle", pin="D12", initial=1),
                     dict(id="e", type="encoder", a="D7", b="D7", push="D8")]:
            with self.assertRaises(ValueError):
                validate(dict(version=1, controls=cfg["controls"]+[item]))

    def test_phase_order(self):
        class Pins:
            now = 0
            log = []
            def digital(self, pin, state):
                self.log.append((self.now, pin, state))
            def advance(self, ns):
                self.now += ns
        io = Pins()
        board = Board(io, dict(version=1, controls=[
            dict(id="wheel", type="encoder", a="D0", b="D1", push="D2")]))
        board.schedule("wheel", 1, 100)
        with self.assertRaises(ValueError):
            board.schedule("wheel", -1, 101)
        board.advance(12_000_100)
        self.assertEqual(io.log[-4:], [(100, 43, False), (3000100, 28, False),
                                       (6000100, 43, True), (9000100, 28, True)])
        with self.assertRaises(ValueError):
            board.schedule("wheel.push", True, 0)
