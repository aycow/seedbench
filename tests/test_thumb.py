"""Synthetic ARM ELF and C++ ABI coverage, no cross-toolchain required."""
import struct
import unittest

from profiling import cpu, thumb
from profiling.itanium import display


def image(code, markers=()):
    """Single executable section with local ELF32 ARM mapping symbols."""
    names = b"\0.text\0$t.1\0$d\0$a\0"
    symbols = bytes(16)
    base = 0x08000000
    for key, pos in markers:
        symbols += struct.pack("<IIIBBH", names.index(key), base+pos, 0, 0, 0, 1)
    header = struct.pack("<16sHHIIIIIHHHHHH", b"\x7fELF\x01\x01\x01", 2, 40, 1,
                         base+1, 52, 84, 0, 52, 32, 1, 40, 4, 2)
    offset = 84 + 4*40
    prog = struct.pack("<8I", 1, offset, base, base, len(code), len(code), 5, 4)
    text = struct.pack("<10I", 1, 1, 6, base, offset, len(code), 0, 0, 2, 0)
    loc = offset + len(code)
    string = struct.pack("<10I", 0, 3, 0, 0, loc, len(names), 0, 0, 1, 0)
    sym = struct.pack("<10I", 0, 2, 0, 0, loc+len(names), len(symbols), 2, 0, 4, 16)
    return header + prog + bytes(40) + text + string + sym + code + names + symbols


class ThumbChecks(unittest.TestCase):
    def test_boundaries(self):
        self.assertEqual([thumb.width(first) for first in (0, 0xe7ff, 0xe800, 0xf000, 0xffff)],
                         [2, 2, 4, 4, 4])
        # IT, hint, wide instruction ending BF08, literal, IT, incomplete wide.
        code = bytes.fromhex("08bf 10bf 00f0 08bf 08bf 18bf 00f0")
        elf = image(code, [(b"$t", 0), (b"$d", 8), (b"$t", 10)])
        self.assertEqual(thumb.predicate_sites(elf), [0x08000000, 0x0800000a])
        self.assertEqual(thumb.predicate_sites(image(code)), [])
        self.assertEqual(thumb.predicate_sites(image(code, [(b"$t", 0), (b"$a", 0)])), [])
        with self.assertRaises(ValueError):
            thumb.predicate_sites(elf[:-1])

    def test_bounded_probes(self):
        many = image(bytes.fromhex("08bf") * 4097, [(b"$t", 0)])
        self.assertEqual(thumb.predicate_sites(many), [])

    def test_calls_even_when_stripped(self):
        code = bytes.fromhex("00bf 00f0 00f8 9847 1847 00f0 00b8 00f0")
        segments = thumb.executable_segments(image(code))
        start = 0x08000000
        self.assertEqual(thumb.call_site(segments, start, 2), start+2)
        self.assertEqual(thumb.call_site(segments, start, 3), start+6)
        for length in (0, 1, 4, 5, 6, 7, 2**32):
            self.assertIsNone(thumb.call_site(segments, start, length))
        self.assertIsNone(thumb.call_site(segments, start+1, 2))

    def test_display(self):
        names = {"_Z7ProcessPKPKfPPfj": "Process(float const* const*, float**, unsigned int)",
                 "_Z8callbackPPfS0_j": "callback(float**, float**, unsigned int)",
                 "_ZL8CallbackPKfPfj": "Callback(float const*, float*, unsigned int)",
                 "_ZN4test3BoxILj16EED2Ev": "test::Box<16u>::~Box()",
                 "_ZZ7ProcessPKPKfPPfjE4step": "Process(float const* const*, float**, unsigned int)::step",
                 "_ZNK3Foo5StartEPFvPvES0_": "Foo::Start(void (*)(void*), void*) const"}
        for raw, label in names.items():
            self.assertEqual(display(raw), label)
        self.assertEqual(cpu.callback_layout(dict(display=display("_Z7ProcessPKPKfPPfj"))), "planar")
        self.assertEqual(cpu.callback_layout(dict(display=display("_ZL8CallbackPKfPfj"))), "interleaved")

    def test_unrecognized_names(self):
        for raw in ("_Z", "_ZN", "_Z1f" + "P"*200 + "v", "_Z7ProcessS9_", "main",
                    "_Z2x", "_Z7ProcessPKPKfPPfj?", "_Z" + "x"*8192):
            self.assertEqual(display(raw), raw)
