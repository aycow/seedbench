import tempfile
import unittest
import wave
from pathlib import Path

from audio import wavcheck as wav


class TestWav(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.ref = Path(tmp.name) / "in.wav"
        self.out = Path(tmp.name) / "out.wav"
        wav.generate(self.ref, 512)
        self.samples = wav.read(self.ref)

    def capture(self, samples):
        with wave.open(str(self.out), "wb") as out:
            out.setparams((2, 2, wav.RATE, 0, "NONE", ""))
            out.writeframes(b"".join(wav.PAIR.pack(*pair) for pair in samples))

    def test_deterministic(self):
        wav.generate(self.out, 512)
        self.assertEqual(self.ref.read_bytes(), self.out.read_bytes())
        self.assertEqual(wav.compare(self.ref, self.out), 0)

    def test_raw_pcm_round_trip(self):
        raw = wav.read_pcm(self.ref)
        self.assertEqual(raw, b"".join(wav.PAIR.pack(*pair) for pair in self.samples))
        wav.write_pcm(self.out, raw)
        self.assertEqual(self.ref.read_bytes(), self.out.read_bytes())
        with self.assertRaises(ValueError):
            wav.write_pcm(self.out, raw[:-1])

    def test_latency(self):
        self.capture([(0, 0)] * 48 + self.samples)
        self.assertEqual(wav.compare(self.ref, self.out, latency=48), 0)
        with self.assertRaises(ValueError):
            wav.compare(self.ref, self.out)

    def test_swap(self):
        self.capture([(b, a) for a, b in self.samples])
        with self.assertRaisesRegex(ValueError, "frame 0"):
            wav.compare(self.ref, self.out)

    def test_dropout(self):
        self.samples[96:144] = [(0, 0)] * 48
        self.capture(self.samples)
        with self.assertRaisesRegex(ValueError, "frame 96"):
            wav.compare(self.ref, self.out)

    def test_truncated(self):
        self.capture(self.samples[:-1])
        with self.assertRaisesRegex(ValueError, "expected 512"):
            wav.compare(self.ref, self.out)

    def test_tolerance(self):
        self.samples[0] = (1, 12000)
        self.capture(self.samples)
        with self.assertRaises(ValueError):
            wav.compare(self.ref, self.out)
        self.assertEqual(wav.compare(self.ref, self.out, tolerance=1), 1)
