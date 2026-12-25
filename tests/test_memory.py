import unittest

from profiling.memory import parse_map, region, runtime


class MemoryTests(unittest.TestCase):
    def test_regions(self):
        self.assertEqual(region(0xc3ffffff), "SDRAM")
        self.assertEqual(region(0xc3ffffff, 2), "unmapped")
        self.assertEqual(region(0x08020000), "unmapped")
        self.assertEqual(region(0x90000000), "QSPIFLASH")

    def test_ld(self):
        mapping = parse_map("""Memory Configuration
RAM 0x24000000 0x80000 xrw
Linker script and memory map
.data
  0x24000000 0x12 load address 0x08000300
""")
        self.assertEqual(mapping["sections"][".data"]["load"], 0x08000300)
        with self.assertRaises(ValueError):
            parse_map("unrelated file")

    def test_runtime(self):
        report = dict(elf=dict(initial_sp=0x20020000), banks={}, sections=[],
                      symbols=[dict(address=31, size=3)], warnings=[])
        rows = dict(stack=[(0x2001fe00, 0x08000630, 12)], touch=[(0, 1 << 31), (32, 5)])
        runtime(report, rows, "(tag: 'ID') non existing peripheral\nRead from non existing peripheral", True)
        self.assertEqual(report["symbols"][0]["cpu_data_bytes"], 2)
        self.assertEqual(report["stack"]["observed_depth"], 512)
        self.assertEqual(len(report["invalid_accesses"]), 1)
