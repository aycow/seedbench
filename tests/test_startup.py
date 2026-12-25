"""Startup diagnostics without real devices or external connections."""
import json
from pathlib import Path
import tempfile
import time
import unittest
from unittest.mock import Mock, patch
from hardware.session import Session, monitor_temp
from hardware.startup import Attempt, StartupError, verify_runtime

class StartupTests(unittest.TestCase):
    def setUp(self):
        td = tempfile.TemporaryDirectory()
        self.addCleanup(td.cleanup)
        self.root = Path(td.name)
        self.a = Attempt("session",self.root)
        self.s = Session(self.root,"renode","example.elf")
        self.s.attempt = self.a
        self.s.launched_at = time.monotonic()
        self.s.proc = Mock()
        self.s.proc.poll.return_value = None
        self.listener = Mock()
        self.peer = Mock()
        self.listener.accept.return_value = self.peer,None

    def test_monitor_scratch(self):
        import os
        with monitor_temp(self.root) as scratch:
            self.assertEqual(Path(scratch).parent.resolve(), self.root.resolve())
        self.assertFalse(Path(scratch).exists())
        checkout = self.root / "user \u03a9"
        checkout.mkdir()
        with monitor_temp(checkout) as scratch:
            normal = Path(tempfile.gettempdir()).resolve()
            expected = normal if os.name == "nt" and str(normal).isascii() else checkout.resolve()
            self.assertEqual(Path(scratch).parent.resolve(), expected)
        self.assertFalse(Path(scratch).exists())
        self.assertTrue(checkout.is_dir())

    def test_early_exit(self):
        self.s.proc.poll.return_value = 4
        with self.assertRaisesRegex(StartupError,"exited before"):
            self.s._await_bridge(self.listener,"ok")
        self.listener.accept.assert_not_called()

    def test_timeout(self):
        with self.assertRaisesRegex(StartupError,"deadline"):
            self.s._await_bridge(self.listener,"ok",timeout=0)

    def test_slow_success(self):
        self.listener.accept.side_effect = [TimeoutError(),TimeoutError(),(self.peer,None)]
        self.peer.recv.side_effect = [b"o",b"k"]
        self.s._await_bridge(self.listener,"ok")
        self.assertEqual(self.a.record['connection'],"verified")

    def test_wrong_peer(self):
        self.peer.recv.return_value = b"no"
        with self.assertRaisesRegex(StartupError,"wrong session"):
            self.s._await_bridge(self.listener,"ok")

    def test_cancel(self):
        path = self.root/"cancel"
        path.touch()
        with patch("sys.daisy_cancel",path,create=True),self.assertRaisesRegex(StartupError,"cancelled"):
            self.s._await_bridge(self.listener,"ok")
        self.assertFalse(path.exists())

    def test_denied_listener(self):
        self.s.proc = None
        self.s.elf = self.root/"test.elf"
        self.s.elf.write_bytes(b"test")
        with patch("hardware.session.handoff",return_value=[]),patch("hardware.session.socket.socket",side_effect=PermissionError(13,"blocked")):
            with self.assertRaisesRegex(StartupError,"local-communication.*13"):
                self.s.__enter__()

    def test_private_export_and_retention(self):
        self.a.step("renode-initialization",connection="listening")
        self.a.observe(b"DR_MODELS_BEGIN secret-firmware 10013")
        self.a.failure(PermissionError(13,"secret-user"),exitCode=1)
        path = self.root/f"failed-{self.a.id}.json"
        for _ in range(14):
            Attempt("backend",self.root).save("ready")
        self.assertEqual(len(list(self.root.glob("recent-*"))),12)
        self.assertNotIn("secret",path.read_text())
        self.assertEqual(json.loads(path.read_bytes())["stage"],"peripheral-initialization")

    def test_changed_manifest(self):
        runtime = self.root/"runtime"
        runtime.mkdir()
        (runtime/"runtime-files.json").write_text("{}")
        (self.root/"version.json").write_text('{"runtime_sha256":"changed"}')
        with self.assertRaisesRegex(ValueError,"manifest mismatch"):
            verify_runtime(runtime,self.a)
        self.assertEqual(self.a.stage,"executable-identity")

    def test_workspace_denied(self):
        self.s.proc = None
        with patch("hardware.session.tempfile.TemporaryFile",side_effect=PermissionError(13,"denied")):
            with self.assertRaisesRegex(StartupError,"workspace.*13"):
                self.s.__enter__()


class StartupProgressTests(unittest.TestCase):
    def test_slow_loading_retains_progress(self):
        from hardware.startup import StartupWatch
        w = StartupWatch(0,60)
        for i,peak in [(0,0),(10,32),(48,55),(59,234)]:
            w.observe(i,'renode-initialization',peak,False)
        self.assertEqual(w.observe(66,'peripheral-initialization',241,True),60)
        self.assertEqual(w.observe(100,'firmware-upload',300,True),50)
        self.assertEqual(w.observe(150,'connection',341,True),0)

    def test_stalled_load_is_bounded(self):
        from hardware.startup import StartupWatch
        w = StartupWatch(0,60)
        for i in range(60):
            w.observe(i,'renode-initialization',45,False)
        self.assertEqual(w.observe(60,'renode-initialization',45,False),0)
        self.assertLess(w.observe(61,'firmware-upload',89,True),0)

    def test_only_first_output_counts(self):
        from hardware.startup import StartupWatch
        w = StartupWatch(0,60)
        w.observe(0,'renode-initialization',None,False)
        w.observe(10,'renode-initialization',None,True)
        self.assertEqual(w.observe(61,'renode-initialization',None,True),9)
        self.assertEqual(w.observe(70,'renode-initialization',None,True),0)

