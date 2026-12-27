"""Profiler invariants. Run with python timing/tests/test_observe30.py."""
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import observe30 as obs
import sampling30


class Signatures(unittest.TestCase):
    def setUp(self):
        self.row = dict(index=0, instructions=120, blocks=11, path=0xfedcba9876543210,
                        interrupts=1, vector=28, arg=48, input=19, output=20,
                        proof=22, rx=96, slot_hz=96029, enter=3, leave=123)
        self.next = dict(self.row, index=1, enter=246, leave=366, rx=192)
        self.state = dict(slot_hz=96029, dma=[{},dict(length=192)])

    def encode(self, *rows):
        return b"".join(obs.ROW.pack(*(row[k] for k in obs.FIELDS)) for row in rows)

    def test_record_size_and_upper_bits(self):
        data = self.encode(self.row, self.next)
        self.assertEqual(len(data), 128)
        self.assertEqual(obs.read_rows(data, 2, 366), [self.row, self.next])

    def test_no_dropped_duplicate_or_partial_rows(self):
        for data, count in [(b"",0), (self.encode(self.row),2),
                            (self.encode(self.row, self.row),2),
                            (self.encode(self.next, self.row),2),
                            (self.encode(self.row, dict(self.next,enter=79,leave=199)),2),
                            (self.encode(self.row, dict(self.next,leave=365)),2),
                            (self.encode(self.row)[:-1],1)]:
            with self.assertRaises(ValueError):
                obs.read_rows(data, count, 366)

    def test_bound_callback_count(self):
        with self.assertRaises(ValueError):
            obs.read_rows(bytes(64*30001), 30001, 2**32)

    def test_unknown_symbol_and_unmapped_address(self):
        for callback in ("missing_callback", "0x40000000"):
            with tempfile.TemporaryDirectory() as tmp:
                elf = Path(tmp)/"input.elf"
                elf.write_bytes(b"demo")
                with patch.object(obs.a,"inspect",return_value={}), \
                     patch.object(obs.a.memory,"analyze",return_value={"symbols":[]}), \
                     patch.object(obs.thumb,"executable_segments",return_value=[(64,b"demo")]), \
                     self.assertRaises(ValueError):
                    obs.profile(elf,Path(tmp),dict(callback=callback,observe=1,samples=1),
                                {},{},lambda r:[0],lambda *args:None)

    def test_dma_gap_or_reset(self):
        obs.check_audio([self.row,self.next], self.state, self.state)
        for change in (dict(rx=0), dict(rx=288), dict(arg=96),dict(vector=15),dict(slot_hz=0)):
            with self.assertRaises(ValueError):
                obs.check_audio([self.row,dict(self.next,**change)],self.state,self.state)
        with self.assertRaises(ValueError):
            obs.check_audio([self.row],self.state,dict(self.state,slot_hz=48000))

    def test_every_field_participates_in_replay_verification(self):
        obs.compare([self.row],[self.row.copy()])
        for field in obs.FIELDS:
            with self.assertRaisesRegex(ValueError, "diverged"):
                obs.compare([self.row],[dict(self.row,**{field:self.row[field]+1})])
        with self.assertRaises(ValueError):
            obs.compare([self.row],[])

    def test_independent_counts_and_path(self):
        rows = [self.row, dict(self.next,path=42), dict(self.next,index=2,blocks=12),
                dict(self.next,index=3,instructions=121), dict(self.next,index=4,interrupts=0)]
        self.assertEqual(len({sampling30.signature(r) for r in rows}),5)

    def test_selected_and_unselected_mismatches_fail_closed(self):
        image = b"demo"
        fake = dict(sha256="0"*64)
        with tempfile.TemporaryDirectory() as tmp:
            elf = Path(tmp)/"input.elf"
            elf.write_bytes(image)
            for i in (0,1):
                work=Path(tmp)/str(i)
                work.mkdir()
                rows=[self.row,self.next]
                divergent=[dict(r, output=32) if ix==i else r for ix,r in enumerate(rows)]
                def run(root,*args):
                    if not (root/"survey").exists():
                        (root/"survey").mkdir()
                        (root/"survey"/"observed").touch()
                        return rows,{},dict(partial=False)
                    return divergent,{},{}
                with patch.object(obs.a,"inspect",return_value=fake), \
                     patch.object(obs.a.memory,"analyze",return_value={"symbols":[]}), \
                     patch.object(obs.thumb,"executable_segments",return_value=[(64,image)]), \
                     patch.object(obs,"run_pass",side_effect=run), \
                     self.assertRaisesRegex(ValueError,"diverged"):
                    obs.profile(elf,work,dict(callback="0x40",observe=2,samples=1),{},
                                dict(lab=True),lambda r:[0],lambda *args:None)
                self.assertFalse(list(work.rglob("*.dtrace")))


if __name__ == "__main__":
    unittest.main()
