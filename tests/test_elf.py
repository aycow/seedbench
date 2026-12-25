import struct
import unittest
from scripts.check_elf import inspect


def sample(machine=40, entry=0x8000001):
    header = struct.pack("<16sHHIIIIIHHHHHH", b'\x7fELF\x01\x01\x01', 2, machine, 1,
                         entry, 52, 0, 0, 52, 32, 1, 0, 0, 0)
    return header + struct.pack("<8I", 1, 84, 0x8000000, 0x8000000, 4, 4, 5, 4) + bytes(4)


class FirmwareTests(unittest.TestCase):
    def test_thumb_address(self):
        self.assertEqual(inspect(sample())["entry"], "0x8000001")

    def test_invalid(self):
        for data in (b"", sample(62), sample()[:-1], sample(entry=0x8000005)):
            with self.subTest(data=data), self.assertRaises(ValueError):
                inspect(data)
