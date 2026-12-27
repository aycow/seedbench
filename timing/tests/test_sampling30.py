import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from sampling30 import classify, periodic, plan, quantiles, reconstruct
from calibrated30 import requested


def fixture(seq):
    return [dict(index=i, instructions=100 + v, path=v, blocks=20) for i, v in enumerate(seq)]


class SamplingTests(unittest.TestCase):
    def test_periods(self):
        for p in (3, 7, 29, 43, 101, 1023):
            data = [int(i % p == 1) for i in range(p*3+1)]
            self.assertEqual(periodic(data), p)
        for a in ([], [5], [2]*87, [1,2,3,1], [2,1,1,2,1,3]):
            self.assertIsNone(periodic(a))

    def test_rare(self):
        seq = [i % 79 for i in range(10240)]
        seq[7889] = 5000
        for count in (2, 4, 12, 64):
            sample = plan(fixture(seq), count)
            self.assertEqual(sample["weights"][7889], 1)
            self.assertEqual(len(sample["selected"]), count)
            self.assertEqual(sum(sample["weights"].values()), len(seq))
            v, q = reconstruct(sample, {k: 100 if k!=7889 else 5000 for k in sample["selected"]})
            self.assertEqual(q["max"], 5000)
            self.assertEqual(q["p95"], 100)
            self.assertEqual(q["mean"], 100 + 4900/len(seq))

    def test_states(self):
        r = fixture([0]*400 + [2]*400)
        self.assertTrue(plan(r)["nonstationary"])
        for x in r:
            x["instructions"] = 101
        self.assertEqual(plan(r)["distinct"], 2)
        for x in r:
            x["path"], x["blocks"] = 5, x["path"]+1
        self.assertEqual(plan(r)["distinct"], 2)

    def test_deterministic(self):
        r = fixture([i*i % 59 for i in range(2048)])
        self.assertEqual(plan(r), plan(r))
        self.assertNotEqual(plan(r), plan(r, seed=42))
        self.assertEqual(plan(fixture([0]))["selected"], [0])

    def test_quantile(self):
        self.assertEqual(quantiles([3,9])["p50"], 6)
        r = fixture([2,5,5,5,5,5,5,5,5,5])
        s = plan(r, 2)
        v, q = reconstruct(s, {k:r[k]["path"] for k in s["selected"]})
        self.assertEqual(v,[2]+[5]*9)
        self.assertEqual(q["mean"],4.7)
        self.assertEqual(q["p50"],5)

    def test_invalid(self):
        for rows in ([], fixture([1,2])[1:], [dict(index=0, instructions=0, blocks=10)]):
            with self.assertRaises(ValueError):
                plan(rows)
        with self.assertRaises(ValueError):
            plan(fixture([1, 2]), 1)
        for costs in ({}, {0:0}, {0:float("inf")}, {0:float("nan")}):
            with self.assertRaises(ValueError):
                reconstruct(plan(fixture([0])), costs)
        for options in ({"seed":True}, {"board":"dfm"}, {"samples":65}, {"observe":30001}, {"duration_ms":0}):
            with self.assertRaises(ValueError):
                requested(options)

    def test_decisions(self):
        for p, expected in ((59,"Comfortable"), (60,"Elevated demand"), (85,"Near deadline"), (100,"Likely overload")):
            self.assertEqual(classify(p, 100), expected)
        self.assertEqual(classify(40,100,drift=True), "Near deadline")
        for v in (0, 100, float("inf")):
            self.assertEqual(classify(102, v, sufficient=False), "Insufficient evidence")


if __name__ == "__main__":
    unittest.main()
