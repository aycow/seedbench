"""Cost-model contract tests with no external software or hardware."""
import sys,unittest
from pathlib import Path
from unittest.mock import patch
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from calibrated30 import assemble,plan,replay,service_overhead,guidance

def example():
    rows=[dict(index=i,instructions=128,path=int(i==42),blocks=10)for i in range(100)]
    s=plan(rows,2)
    details={i:dict(slots=128,counts={'vdiv.f64':100 if i==42 else 1,'vcvt.f32.s32':3},
       v=dict(cycles=240100,steps=[],miss=[0,0,0],history=[400000,240084]))for i in s['selected']}
    return rows,s,details

def result(fixture,scope='callback'):
    return assemble(*fixture,identity='a'*64,frames=48,rate=48000,req=dict(observe=100,scope=scope))

class ModelTests(unittest.TestCase):
    def test_weighted_and_scope(self):
        a=example()
        x=result(a)
        self.assertEqual(x['instruction_mix'],dict(double=1.99,divisions=1.99,conversions=3))
        self.assertEqual(x['model_version'],'M31.1')
        self.assertEqual(x['deadline_classification'],'Elevated demand')
        self.assertTrue(any('divisions' in h for h in x['optimization_candidates']))
        self.assertEqual(result(a,'service')['quantiles']['p50'],240100+service_overhead(48))
    def test_insufficient(self):
        data=example()
        entry=next(iter(data[2].values()))
        entry['unpriced']=1
        self.assertEqual(result(data)['deadline_classification'],'Insufficient evidence')
        entry['counts']['vdiv.f64']=200
        with self.assertRaises(ValueError):result(data)
    def test_flow_control(self):
        self.assertEqual(guidance({},[]),[])
        self.assertTrue('0xabc' in guidance({},[dict(pc='0xabc',wait=10)])[0])
    @patch('calibrated30.subprocess.run')
    def test_stale_analyzer(self,run):
        run.return_value.returncode=0
        run.return_value.stdout=b'{"schema":"seedbench.m30/v1","slots":42,"v":{"cycles":10,"steps":[]}}\n'
        with self.assertRaisesRegex(ValueError,'Unrecognized'):
            replay('cli','elf',{1:'trace'})
        run.return_value.stdout=b'{"error":"unsupported memory (SDRAM, QSPI, unknown, or cross-region)"}\n'
        with self.assertRaisesRegex(ValueError,'SDRAM'):
            replay('cli','elf',{1:'trace'})
if __name__=='__main__':unittest.main()
