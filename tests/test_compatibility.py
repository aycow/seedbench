import struct
import unittest

from scripts.check_elf import handoff
from profiling.cpu import callback_address, callback_layout


def vectors(base, stack=0x20020000, thumb=1, collision=False):
    entry = base + 9
    n = 1 + int(collision)
    header = struct.pack(
        "<16sHHIIIIIHHHHHH",
        b"\x7fELF\x01\x01\x01",
        2,
        40,
        1,
        entry,
        52,
        0,
        0,
        52,
        32,
        n,
        0,
        0,
        0,
    )
    table = struct.pack("<8I", 1, 52 + n * 32, base, base, 12, 12, 5, 4)
    if collision:
        table += struct.pack("<8I", 1, 116, 0x38800008, 0x38800008, 4, 4, 6, 4)
    return header + table + struct.pack("<III", stack, base + 8 + thumb, 0)


class CompatibilityTests(unittest.TestCase):
    def test_vectors(self):
        self.assertEqual(handoff(vectors(0x8000000)), [])
        for base in (0x24000000, 0x90040000):
            self.assertIn(
                f"cpu InitVectorTableOffset {base:#x}", handoff(vectors(base))
            )
            for kwargs in [
                dict(stack=0),
                dict(stack=0x20000004),
                dict(thumb=0),
                dict(thumb=3),
                dict(collision=True),
            ]:
                with self.subTest(base=base, **kwargs), self.assertRaises(ValueError):
                    handoff(vectors(base, **kwargs))
        with self.assertRaises(ValueError):
            handoff(vectors(0x90000000))

    def test_signature_is_optional_and_unambiguous(self):
        symbols = {18: {"display": "anything(float const*, float*, unsigned int)"}}
        self.assertEqual(callback_address({}, None), 0)
        self.assertEqual(callback_address(symbols, None), 18)
        self.assertEqual(callback_layout(symbols[18]), "interleaved")
        symbols[24] = {"display": "f(float**, float**, unsigned int)"}
        self.assertEqual(callback_layout(symbols[24]), "planar")
        self.assertEqual(callback_address(symbols, None), 0)
