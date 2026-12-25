from types import SimpleNamespace
import struct
import threading
import unittest

from live.engine import Engine, Ring, protect


class LiveTests(unittest.TestCase):
    def test_sizes_errors_and_shutdown(self):
        for args in [(12, 128, 64), (64, 64, 128), (64, 1000, 128), (64, 128, 0)]:
            with self.assertRaises(ValueError):
                Engine(None, *args)
        e = Engine(None, 64, 128, 64)
        out = bytearray(b"x"*256)
        e.callback(b"", out)
        self.assertFalse(any(out))
        self.assertEqual(e.bad_sizes, 1)
        e.stop()
        e.callback(bytes(out), out)
        self.assertEqual(e.input.used, 0)

    def test_worker_fault_mutes_and_propagates(self):
        def fail(data):
            raise OSError("Disconnected")

        e = Engine(SimpleNamespace(exchange=fail), 64, 128, 64)
        e.muted = False
        e.start()
        out = bytearray(256)
        e.callback(bytes(256), out)
        e.thread.join(2)
        self.assertTrue(e.muted)
        self.assertIn("Disconnected", e.error)
        e.output.put(b"x"*256)
        e.callback(bytes(256), out)
        self.assertFalse(any(out))
        with self.assertRaisesRegex(RuntimeError, "Disconnected"):
            e.stop()

    def test_ring_ownership(self):
        ring = Ring(3)
        self.assertTrue(ring.put(b"12345678"))
        self.assertFalse(ring.put(b"abcdefgh"))
        part = bytearray(4)
        self.assertTrue(ring.take(part))
        self.assertEqual(part, b"1234")
        self.assertTrue(ring.put(b"abcdefgh"))
        whole = bytearray(12)
        self.assertTrue(ring.take(whole))
        self.assertEqual(whole, b"5678abcdefgh")
        self.assertFalse(ring.take(part))
        self.assertFalse(ring.put(b"1"))

    def test_muting_starvation_and_recovery(self):
        e = Engine(None, 64, 128, 128)
        buf = bytearray(256)
        data = bytes([1])*256
        e.output.put(data)
        e.callback(data, buf)
        self.assertEqual(e.played, 0)
        e.output.put(data)
        e.callback(data, buf)
        self.assertFalse(any(buf))
        e.muted = False
        e.callback(data, buf)
        self.assertEqual(buf, data)
        e.callback(data, buf)
        self.assertFalse(any(buf))
        self.assertEqual((e.overruns, e.underruns), (2, 1))
        e.output.put(data*2)
        e.callback(data, buf)
        self.assertEqual(buf, data)
        self.assertTrue(e.primed)
        self.assertEqual(struct.unpack("<hh", protect(struct.pack("<hh", -32768, 32767))), (-3244, 3243))

    def test_stalled_worker(self):
        entered, resume = threading.Event(), threading.Event()

        def exchange(data):
            entered.set()
            resume.wait(2)
            return bytes(len(data))

        engine = Engine(SimpleNamespace(exchange=exchange, outputs=dict), 64, 128, 64)
        data = bytes(256)
        dest = bytearray(256)
        engine.start()
        try:
            engine.callback(data, dest)
            self.assertTrue(entered.wait(1))
            for _ in range(16):
                engine.callback(data, dest)
            self.assertEqual(engine.overruns, 14)
            self.assertEqual(engine.produced, 0)
            self.assertFalse(any(dest))
        finally:
            resume.set()
            engine.stop()
