"""Cross-check analyzer behavior on retained fixture and exception traces."""
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess

out=Path(__file__).resolve().parents[2]/"out/m23/fixtures"
tool=out.parent/("SeedTiming.exe" if os.name=="nt" else "SeedTiming")


def report(name):
    return json.loads(subprocess.check_output([tool,"inspect",out/name/"deflate.dtrace"]))


def main():
    summary=json.loads((out/"summary.json").read_bytes())
    cpu=report("cpu")
    assert cpu["predicates"]["unresolved"]==18
    observed=report("cpu_hook")
    predicates=observed["predicates"]
    assert (predicates["passed"],predicates["failed"],predicates["unresolved"])==(10,8,0)
    expected=[s for block in summary["groups"]["cpu"]["it_blocks"] for s in block["slots"]]
    assert [(s["pc"],s["itstate"],s["expected"]) for s in expected]==[
        (s["pc"],s["itstate"],s["passed"]) for s in predicates["examples"]]
    system=report("system")
    assert system["interrupts"]["max_depth"]==2
    assert system["interrupts"]["entries"]=={"11":3,"14":3,"15":1}
    assert system["coverage"]["missing_scalar_or_multi"]==1 and system["with_memory"] is None
    # Isolate a blind spot with independent disassembly, native PC and PPB writes.
    d=out/"system"
    literal_pc=0x08000180
    target=0x080001c4
    events=list(struct.iter_unpack("<4IQ",(d/"events").read_bytes()))
    assert literal_pc in [int(s,16) for s in (d/"native.trace").read_text().splitlines()]
    assert (12,literal_pc,2,0x4810,0) in events
    assert (literal_pc+4)&~3==target-64
    assert not any(tag in (20,22) and (ip==literal_pc or addr==target) for tag,ip,addr,_,_ in events)
    assert (21,literal_pc+2,0xe000eda0,4,0x03030025) in events
    image=(d/"fixture.elf").read_bytes()
    base=struct.unpack_from("<I",image,28)[0]
    pos,va=struct.unpack_from("<II",image,base+4)
    assert struct.unpack_from("<I",image,target-va+pos)[0]==0x03030025
    assert report("memory")["coverage"]["missing_scalar_or_multi"]==0
    fault=report("fault")
    assert fault["coverage"]["unsupported"]=={"udf":2}
    result=dict(schema=1,analyzer_sha256=hashlib.sha256(tool.read_bytes()).hexdigest(),
        compared_it_states=len(expected),predicate_pass=10,predicate_fail=8,
        fault_unsupported_slots=2,system_missing_memory=[dict(pc=literal_pc,address=target,value=0x03030025)],
        handler_counts=system["interrupts"]["entries"],withheld_memory_estimate=True)
    (out/"rust-crosscheck.json").write_text(json.dumps(result,indent=2))
    print(result)


if __name__=="__main__":main()
