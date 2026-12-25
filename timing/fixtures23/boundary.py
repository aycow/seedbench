"""Exercise the instruction cap inside IT using a separate observed prefix."""
import json
from suite import EVENT, out, pack, observe, BUDGET, unpack
from oracles import instruction_rows


def main():
    baseline=out/"cpu"
    path=out/"cpu_cut"
    path.mkdir(exist_ok=True)
    positions=[int(x,16) for x in (baseline/"native.trace").read_text(encoding="utf-8-sig").splitlines()]
    rows=iter(instruction_rows(baseline))
    pc=next(pc for pc,_,op in rows if op=="ittee")
    first=next(rows)[0]
    following=next(rows)[0]
    limit=positions.index(first)+1
    assert positions[limit-2:limit+1]==[pc,first,following]
    info=observe(baseline/"fixture.elf",path,warm_ms=0,ms=BUDGET["cpu"],
                 instructions=limit,predicate_pcs=[pc,first,following])
    target=path/"deflate.dtrace"
    if target.exists():target.unlink()
    pack(path,target)
    recorded=[]
    widths={}
    for tag,a,b,c,d in EVENT.iter_unpack((path/"events").read_bytes()):
        if tag==12:widths[a]=b
        if tag==1:
            for _ in range(b):
                recorded.append(a)
                a+=widths[a]
    result=dict(requested=limit,observed=len(recorded),all_slots=info["all_slots"],
                native_prefix=recorded==positions[:len(recorded)],reason=info["reason"],
                last_pc=recorded[-1],last_requested_pc=first,next_pc=following,
                actual_next=positions[len(recorded)] if len(recorded)<len(positions) else None,
                predicates=info["predicates"],drops=info["drops"])
    print(result)
    (path/"result.json").write_text(json.dumps(result,indent=2))
    assert info["reason"]=="instructions" and info["drops"]==0
    assert result["native_prefix"] and info["all_slots"]==len(positions)
    assert info["observed_slots"]==len(recorded)>=limit


if __name__=="__main__":main()
