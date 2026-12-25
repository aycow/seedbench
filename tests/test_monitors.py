from pathlib import Path
import sys
import unittest

from profiling.monitors import activity, Monitor, snapshots


class MonitorChecks(unittest.TestCase):
    def test_split_register_response(self):
        scripts = str(Path(__file__).resolve().parents[1] / "scripts")
        sys.path.insert(0, scripts)
        try:
            from test_models import register_values
        finally:
            sys.path.remove(scripts)
        info = "[23:45:54.9167] [INFO] machine-0: Machine paused.\r\n"
        response = "0x0000000000000060"
        for pos in range(1, len(response)):
            log = "0x09\n" + response[:pos] + info + response[pos:] + "\r\n0x08\n"
            self.assertEqual(register_values(log), [9, 96, 8])
        self.assertEqual(register_values("0x1\n0x2\n"), [1, 2])
        self.assertEqual(register_values("0x1" + info.replace("INFO", "ERROR") + "2\n"), [])

    def test_nested_and_incomplete(self):
        events = [("line", 0, 10, 21, 1), ("interrupt", 0, 10, 28, 1),
                  ("interrupt", 3, 10, 15, 1), ("interrupt", 7, 12, 0, 0),
                  ("interrupt", 9, 14, 0, 0), ("interrupt", 12, 20, 28, 1)]
        result = activity(dict(signal=[(21, 1, 10, 10)], timeline=events), 30)
        rx, tick = result["interrupts"]
        self.assertEqual(rx["external_irq"], 12)
        self.assertEqual(rx["active_hz"], 1e8)
        self.assertEqual(rx["inclusive_instructions"], 9)
        self.assertEqual(tick["inclusive_instructions"], 4)
        self.assertIsNone(tick["active_hz"])
        self.assertEqual(result["open_interrupts"], 1)
        self.assertEqual(result["timeline"][3]["name"], "SysTick")

    def test_snapshot(self):
        models = [Monitor("gpio", {"pin": "gpio ReadDoubleWord 16"})]
        log = "0x0012\nsnapshot-gpio\n0x0008\nend-snapshot\n0x0000"
        self.assertEqual(snapshots(log, models), {"gpio": {"pin": 8}})
        with self.assertRaises(ValueError):
            snapshots(log.replace("0x0008", ""), models)
