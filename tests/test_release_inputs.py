"""Bounded desktop I/O without a VM, compiler, UI or audio device."""
import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest.mock import patch

from audio import wavcheck
from profiling.memory import table_string

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
try:
    import desktop_host as host
finally:
    sys.path.remove(str(Path(__file__).resolve().parents[1] / "scripts"))


class ReleaseInputs(unittest.TestCase):
    def setUp(self):
        path = tempfile.TemporaryDirectory()
        self.addCleanup(path.cleanup)
        self.folder = Path(path.name)
        self.project = self.folder / "Panel Ω.daisy"
        self.wav = self.folder / "Clip é.wav"

    def test_project_envelope(self):
        for raw in (b"[]", b"{}", b'{"version":true,"board":"seed3"}',
                    b'{"version":1,"board":"seed3","firmware":false}',
                    b'{"version":1,"board":"seed3","firmware":"example:missing"}'):
            with self.subTest(raw=raw), self.assertRaises(ValueError):
                self.project.write_bytes(raw)
                host.load_project(self.project)

    def test_symbol_names(self):
        self.assertEqual(table_string(b"\0gain\0", 1), "gain")
        self.assertEqual(len(table_string(b"a" * 4096 + b"\0", 0)), 4096)
        for data in (b"name", b"a" * 4097 + b"\0", b"two\nlines\0"):
            with self.assertRaisesRegex(ValueError, "ELF"):
                table_string(data, 0)

    def test_invalid_json(self):
        for raw in (b'{"version":1,"board":"seed3","board":"seed3"}',
                    b'\xff', b'{"version":', b'{"n":NaN}', b'{"n":1e400}'):
            with self.subTest(raw=raw), self.assertRaisesRegex(ValueError, 'JSON'):
                self.project.write_bytes(raw)
                host.load_project(self.project)

    def test_assets(self):
        project = dict(version=1, board="seed3", firmware="example:controls", audioFile=self.wav.name)
        self.project.write_text(json.dumps(project), encoding="utf-8-sig")
        self.assertEqual(host.load_project(self.project)["audioFile"], str(self.wav))
        for name in ("file\nname.wav", "abc:clip.wav", "../source.wav", "folder\\clip.wav"):
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "sibling"):
                host.resolve(dict(project, audioFile=name), self.project)
        with patch.object(Path, "is_symlink", return_value=True):
            with self.assertRaisesRegex(ValueError, "sibling"):
                host.resolve(project, self.project)

    def test_failed_output(self):
        self.project.write_bytes(b"original")
        with patch("desktop_host.os.replace", side_effect=PermissionError):
            with self.assertRaises(PermissionError):
                host.write_file(self.project, ".daisy", b"new")
        self.assertEqual(self.project.read_bytes(), b"original")
        self.assertEqual(list(self.folder.iterdir()), [self.project])

    def test_read_limit(self):
        self.project.write_bytes(b"{} ")
        self.assertEqual(host.read_json(self.project, ".daisy", 3), {})
        with self.assertRaisesRegex(ValueError, "Choose"):
            host.read_json(self.project, ".daisy", 2)

    def test_wav_limits(self):
        wavcheck.write_pcm(self.wav, b"\x00" * 16)
        self.assertEqual(len(wavcheck.read_pcm(self.wav, max_frames=4)), 16)
        with self.assertRaisesRegex(ValueError, "at most"):
            wavcheck.read_pcm(self.wav, max_frames=3)
        raw = self.wav.read_bytes()
        for data in (b"short", raw[:-1], raw[:40] + struct.pack("<I", 15) + raw[44:],
                     raw[:40] + struct.pack("<I", 1024) + raw[44:]):
            with self.subTest(length=len(data)), self.assertRaises(ValueError):
                self.wav.write_bytes(data)
                wavcheck.read_pcm(self.wav)


if __name__ == "__main__":
    unittest.main()
