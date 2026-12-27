"""No Renode process, device access or wall-clock deadlines."""
import queue
import unittest
from unittest.mock import Mock
from hardware.session import Session
from live.engine import Engine


class ProducerTiming(unittest.TestCase):
    def test_partial_cost_and_controls(self):
        board = Mock()
        board.outputs.return_value = {}
        e = Engine(board, frames=64, synthetic=True)
        e.input.put(bytes(64*4*4))
        e.set("gain", .5)
        e.set("mute", True)
        e.set("mute", False)
        e.idle_wait = lambda _: e.stop_flag.set()
        e._work()
        self.assertIsNone(e.error)
        self.assertEqual(len(e.timeline), 4)
        self.assertEqual([q[0] for q in e.control_history], [1, 2, 3])
        self.assertEqual(e.last_control[3], 0)
        self.assertEqual([q.args for q in board.schedule.call_args_list],
                         [("gain", .5), ("mute", True), ("mute", False)])
        for j, row in enumerate(e.timeline):
            block = dict(zip(e.timeline_fields, row))
            self.assertEqual(block["block"], j+1)
            self.assertEqual(e.service_ns[j], block["publish_ns"] - block["start_ns"])
            self.assertEqual(e.iteration_ns[j], block["end_ns"] - block["loop_ns"])
            self.assertGreaterEqual(e.iteration_ns[j], e.service_ns[j])
            if j:
                self.assertEqual(block["loop_ns"], e.timeline[j-1][10])

    def test_bounded_receipts_and_backpressure(self):
        e = Engine(None, frames=64)
        for i in range(128):
            e.set("dial", 1)
        with self.assertRaises(queue.Full):
            e.set("dial", 1)
        dest = bytearray(64*4)
        for i in range(256):
            e.primed = True
            e.consume(dest)
        self.assertEqual(len(e.incidents), 128)
        self.assertEqual(e.underruns, 256)
        self.assertEqual(e.control_history.maxlen, 512)
        self.assertEqual(e.timeline.maxlen, 512)
        self.assertEqual(e.iteration_ns.maxlen, 2048)

    def test_clock_never_armed_while_profiling(self):
        for options in [dict(profile=True), dict(serial_probe=True)]:
            with self.assertRaises(ValueError):
                Session(".", "unused", "unused", stream_jit=True, **options)
            handle = Session(".", "unused", "unused", **options)
            with self.assertRaises(ValueError):
                handle.stream_clock(True)
            self.assertFalse(handle.persistent_clock)

    def test_fault_before_publication(self):
        board = Mock()
        board.exchange_into.side_effect = RuntimeError("emulator lost")
        e = Engine(board, frames=64)
        e.muted = False
        e.input.put(bytes(64*4))
        e._work()
        self.assertEqual(e.phase, "fault")
        self.assertIn("lost", e.error)
        self.assertTrue(e.muted)
        self.assertFalse(e.timeline)
        self.assertEqual(e.produced, 0)
        self.assertEqual(e.output.used, 0)
