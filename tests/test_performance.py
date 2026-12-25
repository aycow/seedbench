import unittest
import tempfile
from pathlib import Path
from audio import wavcheck as wav

from profiling.performance import analyze


def devices():
    return dict(clock=dict(core_hz=400_000_000, pll_source=0x600042, pll3=0x1f031f26, sai_selector=2),
                sai=dict(a_slot=0xffff0180, a_cr1=0x4302c0, slot_hz=96029, slots=960,
                         underruns=0, overruns=0),
                dma=dict(rx_words=960, tx_words=961, rx_length=192, tx_length=192,
                         tx_errors=0, rx_errors=0))


class AudioChecks(unittest.TestCase):
    def test_rate_guard(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "unsupported.wav"
            wav.write(path, [(0, 1)], 44100)
            with self.assertRaises(ValueError):
                wav.profile_rate(path)

    def test_pending_vs_missing(self):
        samples = [dict(start_ns=i*1000000, frames=48, instructions=394) for i in range(9)]
        cpu = dict(callback_address=8, callbacks=samples)
        self.assertEqual(analyze(cpu, devices())["issues"], [])
        samples.pop(3)
        result = analyze(cpu, devices())
        self.assertEqual(result["late_start_indices"], [3])
        self.assertEqual(result["missed_starts_lower_bound"], 1)
        hw = devices()
        hw["dmamux"] = dict(c0cr=88, c1cr=87)
        self.assertTrue(any("DMAMUX" in msg for msg in analyze(cpu, hw)["issues"]))

    def test_budget(self):
        cpu = dict(callback_address=8, callbacks=[
            dict(start_ns=i * 1000000, instructions=10 + i, frames=48) for i in range(10)])
        report = analyze(cpu, devices(), 1.5)
        self.assertEqual(report["issues"], [])
        self.assertEqual(report["nominal_cycles_per_block"], 400000)
        self.assertEqual(report["simulated_hz"], 96029 / 2)
        self.assertAlmostEqual(report["scheduled_hz"], 1e9 / (2 * 10414))
        self.assertAlmostEqual(report["configured_hz"], 16000000 * 295 / (6 * 16 * 4 * 256))
        self.assertEqual(report["estimated_callback_cycles"]["mean"], 14.5 * 1.5)
        self.assertIsNone(analyze(cpu, devices())["estimated_callback_cycles"])

    def test_faults(self):
        hw = devices()
        hw["dma"]["tx_errors"] = 1
        hw["sai"]["overruns"] = 1
        cpu = dict(callback_address=8, callbacks=[dict(start_ns=0, frames=48, instructions=None)])
        result = analyze(cpu, hw)
        self.assertEqual(result["missed_starts_lower_bound"], 8)
        self.assertIn("DMA transfer error", result["issues"])
        self.assertIn("SAI FIFO discontinuity", result["issues"])
        self.assertIsNone(result["callback_instructions"])

    def test_no_callback_symbol(self):
        result = analyze(dict(callback_address=None, callbacks=[]), devices())
        self.assertIsNone(result["missed_starts_lower_bound"])
