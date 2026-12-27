import unittest
from unittest.mock import Mock, patch

from profiling.cpu import analyze, callback_address, functions


class CPUChecks(unittest.TestCase):
    def test_calls_and_unknown_blocks(self):
        symbols = functions({"symbols": [
            dict(address=4, name="Start", kind="function", size=8),
            dict(address=12, name="Process", kind="function", size=4)]})
        self.assertEqual(callback_address(symbols, "0xd"), 12)
        rows = dict(cpu=[(10, 10, 1000)], block=[(4, 2, 4), (12, 2, 4), (22, 1, 2)],
                    edge=[(4, 2, 12, 2), (12, 1, 4, 1)],
                    callbacks=[("enter", 2, 100, 48), ("return", 4, 110), ("enter", 9, 800, 48)])
        code = bytes.fromhex("0020 8047 00bf 00bf 7047")
        with patch("profiling.thumb.executable_segments", return_value=[(4, code)]):
            report = analyze(Mock(), symbols, rows, 12)
        self.assertEqual(report["calls"], [dict(site=6, caller="Start", callee="Process",
                                                 target=12, calls=2)])
        self.assertEqual(report["functions"][-1]["name"], "[unattributed]")
        self.assertEqual([s["instructions"] for s in report["callbacks"]], [2, None])
