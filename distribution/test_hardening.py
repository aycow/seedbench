"""Deterministic file-clock and per-monitor configuration regressions, no audio I/O."""
from pathlib import Path
from types import SimpleNamespace
import sys
import tempfile
import unittest
from unittest.mock import Mock

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT/"scripts"), str(ROOT)]
from desktop_host import Desktop
from live.engine import Ring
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
        engine = SimpleNamespace(frames=64,prebuffer=128,input=Ring(128),output=Ring(128),
                                 callback=Mock(),error=None)
        # Bound the loop even if the implementation stops calling wait().
        stop = Mock()
        stop.is_set.side_effect = [False] * 5 + [True]
        ctx = SimpleNamespace(app=SimpleNamespace(engine=engine), cursor=0,
                              source=bytes(range(255))*4, paused=False, error=None,
                              stop_feed=stop,backpressure_waits=0,pacing_slip_s=0.)
        return engine, ctx

    def test_prefill_and_backpressure_keep_the_first_blocks(self):
        engine,ctx = self.feed_fixture()
        opening = bytearray(512)
        def advance(_):
            if ctx.stop_feed.wait.call_count == 1:
                self.assertEqual(engine.input.used,128)
                engine.callback.assert_not_called()
                self.assertTrue(engine.output.put(bytes(512)))
            elif ctx.stop_feed.wait.call_count == 2:
                # Consumer still has not taken anything from the full input ring.
                self.assertEqual(ctx.cursor,128)
                engine.callback.assert_not_called()
                self.assertTrue(engine.input.take(opening))
        ctx.stop_feed.wait.side_effect = advance
        Desktop.feed(ctx)
        self.assertIsNone(ctx.error)
        self.assertEqual(ctx.backpressure_waits,1)
        self.assertEqual(opening,ctx.source[:512])
        engine.callback.assert_called_once_with(ctx.source[512:768],bytearray(256))
        self.assertEqual(ctx.cursor,192)

    def test_peripheral_only_and_pause(self):
        for state in ("pause","peripheral"):
            engine,ctx = self.feed_fixture()
            engine.tick = Mock()
            ctx.paused = state == "pause"
            engine.peripheral_only = state == "peripheral"
            Desktop.feed(ctx)
            self.assertIsNone(ctx.error)
            self.assertEqual(ctx.cursor,0)
            self.assertEqual(engine.input.used,0)
            engine.callback.assert_not_called()
            self.assertEqual(engine.tick.set.call_count,5 if engine.peripheral_only else 0)


if __name__ == "__main__":
    unittest.main()

