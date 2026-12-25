from array import array
from pathlib import Path
import sys
import tempfile
import unittest
import wave

from audio.loopback import RATE, CODE, generate, analyze


class LoopbackTests(unittest.TestCase):
    def test_measured_lags_with_loss_inversion_and_boundary(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)/"fixture.wav"
            generate(path, 1, 3)
            with self.assertRaises(FileExistsError):
                generate(path, 1, 3)
            with wave.open(str(path)) as f:
                self.assertEqual(f.getnframes(), 3*RATE)
            data = array("h", [0])*(8*RATE)
            for n, delay in enumerate((576, 1536, None)):
                start = (n+1)*RATE-24
                for i, value in enumerate(CODE):
                    data[2*(start+i)] = 1000*value
                    if delay:
                        data[2*(start+delay+i)+1] = -80*value
            if sys.byteorder != "little":
                data.byteswap()
            with wave.open(str(path), "wb") as output:
                output.setparams((2, 2, RATE, 0, "NONE", "not compressed"))
                output.writeframes(data.tobytes())
            result = analyze(path, 24, 3)
            self.assertEqual((result["matched"], result["reference"]), (2, 3))
            self.assertFalse(result["complete"])
            self.assertEqual(result["latency_ms"], dict(p50=12, p95=32, p99=32, max=32))
