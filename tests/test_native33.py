"""No physical endpoints, audio files, or Renode installation needed."""
import os
import queue
import unittest
from unittest.mock import patch, Mock
from live.engine import Engine
from live.device33 import scheduling


class Harness:
    def __init__(self):
        self.inputs = queue.Queue(2)
        self.deliveries = queue.Queue(2)
        self.muted = False
        self.session = Mock(now=0)
        self.commands = []

    def outputs(self):
        return {}

    def schedule(self, key, value):
        self.commands.append((key, value))

    def pull(self, timeout_ms):
        try:
            return self.inputs.get(timeout=timeout_ms / 1000)
        except queue.Empty:
            return None

    def set(self, muted):
        self.muted = muted

    def push(self, data):
        self.deliveries.put_nowait(bytes(data))

    def exchange_into(self, data, dac):
        self.session.now += 1
        dac[:] = data[::-1]


class NativeWorker(unittest.TestCase):
    def setUp(self):
        self.device = Harness()
        self.engine = Engine(self.device, 128, synthetic=True)
        self.engine.native = self.device
        self.engine.idle_wait = Mock(side_effect=AssertionError("polling"))
        self.addCleanup(lambda: self.engine.stop() if self.engine.thread.is_alive() else None)

    def test_native_transactions(self):
        e, d = self.engine, self.device
        e.set("knob", .25)
        e.start()
        for b in (bytes(range(256))*2, b"\x00"*512, bytes(reversed(range(256)))*2):
            d.inputs.put_nowait(b)
            self.assertEqual(d.deliveries.get(timeout=1), b[::-1])
        e.stop()
        self.assertIsNone(e.error)
        self.assertEqual(d.commands, [("knob", .25)])
        self.assertEqual((e.produced, d.session.now, e.input.used, e.output.used), (384, 3, 0, 0))
        e.idle_wait.assert_not_called()

    def test_stop_without_input(self):
        self.engine.start()
        self.engine.stop()
        self.assertFalse(self.engine.thread.is_alive())
        self.assertEqual(self.device.session.now, 0)

    def test_failed_transaction_mutes(self):
        self.device.inputs.put_nowait(b"bad")
        self.engine.start()
        self.engine.thread.join(timeout=1)
        self.assertTrue(self.device.muted)
        with self.assertRaises(RuntimeError):
            self.engine.stop()
        self.assertIn("Invalid native input", self.engine.error)
        self.assertEqual(self.device.session.now, 0)

    def test_failed_backend_mutes(self):
        self.device.exchange_into = Mock(side_effect=OSError("disconnected"))
        self.device.inputs.put_nowait(bytes(512))
        self.engine.start()
        self.engine.thread.join(timeout=1)
        self.assertTrue(self.device.muted)
        with self.assertRaises(RuntimeError):
            self.engine.stop()
        self.assertIn("disconnected", self.engine.error)
        self.assertTrue(self.device.deliveries.empty())

    def test_bounded_profile(self):
        with patch.dict(os.environ, {}, clear=True):
            self.assertEqual(scheduling(), dict(mmcss="pro", priority="normal", ideal=-1, pin=-1))
            for key, value in (("PRIORITY","critical"), ("MMCSS","invalid"), ("PIN","64"), ("IDEAL","-2")):
                with patch.dict(os.environ, {"SEEDBENCH_M33_AUDIO_"+key: value}):
                    with self.assertRaises(ValueError):
                        scheduling()

    def test_free_collector_requires_live_opt_in(self):
        from hardware.session import Session
        args = (".", "renode", "unused.elf")
        with patch.dict(os.environ, {"SEEDBENCH_M33_FREE_GC": "1"}):
            self.assertTrue(Session(*args, stream_jit=True, live_gc=True).free_collector)
            self.assertFalse(Session(*args, stream_jit=True).free_collector)
            self.assertFalse(Session(*args).free_collector)
            with self.assertRaises(ValueError):
                Session(*args, live_gc=True)
        with patch.dict(os.environ, {"SEEDBENCH_M33_FREE_GC": "other"}):
            self.assertFalse(Session(*args, stream_jit=True, live_gc=True).free_collector)
