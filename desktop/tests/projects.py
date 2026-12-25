"""Portable and recoverable project IO tests. Never opens devices."""
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/"scripts"))
from desktop_host import Desktop, load_project, resolve, firmware
from build import digest


class ProjectTests(unittest.TestCase):
    def setUp(self):
        self.app = Desktop()
        self.folder = TemporaryDirectory()
        self.path = Path(self.folder.name)/"gain.daisy"
        self.elf = firmware("example:controls")
        self.p = dict(version=1,board="seed2-dfm",name="gain",firmware=self.elf.name,
                      audioFile="demo",hash=digest(self.elf))

    def tearDown(self):
        self.app.close()
        self.app.temp.cleanup()
        self.folder.cleanup()

    def test_save_and_relink(self):
        self.app.dispatch(dict(op="save",path=str(self.path),project=self.p))
        loaded=load_project(self.path)
        self.assertFalse(Path(loaded["firmware"]).exists())
        self.assertNotIn(str(ROOT),self.path.read_text())
        self.app.dispatch(dict(op="save",path=str(self.path),project=self.p,
                               assets={"firmware":self.elf}))
        relinked=self.app.check(dict(firmware=loaded["firmware"],hash=self.p["hash"]))
        self.assertEqual(relinked.read_bytes(), self.elf.read_bytes())
        relinked.write_bytes(b"different")
        with self.assertRaisesRegex(ValueError,"fingerprint"):
            self.app.check(dict(firmware=loaded["firmware"],hash=self.p["hash"]))
        with self.assertRaisesRegex(ValueError,"different"):
            self.app.dispatch(dict(op="save",path=self.path,project=self.p,
                                   assets={"firmware":self.elf}))
        self.assertEqual(relinked.read_bytes(),b"different")

    def test_invalid_project(self):
        for name in ("../example.elf", "C:\\example.elf", "sub/path.elf", "bad.cmd"):
            with self.assertRaises(ValueError):
                resolve(dict(self.p,firmware=name),self.path)
        self.path.write_text(json.dumps(dict(self.p,version=2)))
        with self.assertRaisesRegex(ValueError,"version"):
            load_project(self.path)

    def test_missing_audio(self):
        with self.assertRaisesRegex(ValueError,"import a WAV"):
            self.app.dispatch(dict(op="start",devices=None))

    def test_no_arbitrary_operations(self):
        with self.assertRaises(ValueError):
            self.app.dispatch(dict(op="write_memory"))
        with self.assertRaises(ValueError):
            self.app.dispatch(dict(op="export",path="none.wav"))


if __name__=="__main__":
    unittest.main()
