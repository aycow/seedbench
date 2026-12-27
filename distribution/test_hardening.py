"""Deterministic file-clock and per-monitor configuration regressions, no audio I/O."""
from pathlib import Path
from types import SimpleNamespace
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT/"scripts"), str(ROOT)]
from desktop_host import Desktop
from live.engine import Engine, FileClock
from hardware.session import private_config


class DistributionTests(unittest.TestCase):
    def test_monitor_paths_are_private(self):
        with tempfile.TemporaryDirectory() as d:
            folders = [Path(d)/f"private {n}" for n in range(3)]
            for folder in folders:
                folder.mkdir()
                flag,path = private_config(folder)
                self.assertEqual(flag, "--config")
                self.assertEqual(Path(path).parent,folder)
                self.assertEqual(Path(path).read_text().splitlines(),
                                 ["[general]", f"history-path = {folder/'history'}"])
                with self.assertRaises(FileExistsError):
                    private_config(folder)

    def feed_fixture(self):
        engine = Engine(None, frames=64, capacity=128, prebuffer=128)
        # Bound the loop even if the implementation stops calling wait().
        stop = Mock()
        stop.is_set.side_effect = [False] * 5 + [True]
        ctx = SimpleNamespace(app=SimpleNamespace(engine=engine), cursor=0,
                              source=bytes(range(255))*4, paused=False, error=None,
                              stop_feed=stop,backpressure_waits=0,pacing_slip_s=0.)
        ctx.preview = FileClock(engine, ctx.source)
        return engine, ctx

    def test_prefill_and_backpressure_keep_the_first_blocks(self):
        engine,ctx = self.feed_fixture()
        opening = bytearray()

        def advance(_):
            # Return a block from the worker at each prefill wait. The second
            # wait must occur even when the input ring already has free room.
            self.assertEqual(engine.input.written, 128)
            self.assertEqual(engine.callbacks, 0)
            self.assertEqual(ctx.preview.cursor, 0)
            block = bytearray(256)
            self.assertTrue(engine.input.take(block))
            self.assertTrue(engine.output.put(block))
            opening.extend(block)

        with patch("live.engine.time.sleep", side_effect=advance) as wait:
            Desktop.feed(ctx)
        self.assertIsNone(ctx.error)
        self.assertEqual(wait.call_count, 2)
        self.assertEqual(opening, ctx.source[:512])
        self.assertEqual(engine.callbacks, 1)
        self.assertEqual(ctx.preview.cursor, 64)
        self.assertEqual(engine.input.written, 192)
        self.assertEqual(engine.input.written - engine.played, 128)
        self.assertFalse(ctx.preview.submit())
        next_block = bytearray(256)
        self.assertTrue(engine.input.take(next_block))
        self.assertEqual(next_block, ctx.source[512:768])
        self.assertTrue(engine.output.take(next_block))
        self.assertEqual(next_block, ctx.source[256:512])
        self.assertFalse(any(ctx.preview.discard))
        self.assertEqual(ctx.preview.missed, 0)

    def test_peripheral_only_and_pause(self):
        for state in ("pause","peripheral"):
            engine,ctx = self.feed_fixture()
            engine.tick = Mock()
            ctx.paused = state == "pause"
            engine.peripheral_only = state == "peripheral"
            Desktop.feed(ctx)
            self.assertIsNone(ctx.error)
            self.assertEqual(ctx.preview.cursor, 0)
            self.assertEqual(engine.input.used,0)
            self.assertEqual(engine.callbacks, 0)
            self.assertEqual(engine.tick.set.call_count,5 if engine.peripheral_only else 0)


if __name__ == "__main__":
    unittest.main()

