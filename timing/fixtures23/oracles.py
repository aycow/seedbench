"""Probe-specific architectural checks independent of the estimator."""
import re
import struct

# Taken from hand evaluation of the ten comparisons in cases.integer().
# Each list entry names a static IT block, including both blocks of it_flags_last.
EXPECTED = ("1", "0", "01", "10", "101", "1100", "10", "1", "1", "0")


def instruction_rows(d):
    for line in (d/"disassembly.txt").read_text().splitlines():
        match=re.match(r"^\s*([0-9a-f]+):\s+([0-9a-f]{4})(?: [0-9a-f]{4})?\s+(\w+)",line)
        if match:
            yield int(match[1],16), int(match[2],16), match[3]


def state(xpsr):
    return ((xpsr >> 8) & 0xfc) | ((xpsr >> 25) & 3)


def condition(cond, xpsr):
    n,z,c,v=(bool(xpsr&(1<<b)) for b in range(31,27,-1))
    positive=[z,c,n,v,c and not z,n==v,not z and n==v,True]
    return positive[cond>>1] ^ bool(cond&1)


def cpu_checks(d, records, omitted):
    flags=dict(records)
    pending=iter(instruction_rows(d))
    blocks=[]
    expected_skips=[]
    for pc,code,op in pending:
        if not re.fullmatch(r"it[te]*",op):continue
        outcome=EXPECTED[len(blocks)]
        assert len(outcome)==len(op)-1
        if records:
            assert pc in flags and state(flags[pc])==0
        it=code&0xff
        slots=[]
        for char in outcome:
            addr,_,mnemonic=next(pending)
            if char=="0":expected_skips.append(addr)
            if records:
                # No flag-writing IT instruction occurs before the final slot.
                assert condition(it>>4,flags[pc])==(char=="1")
            if addr in flags:
                assert it==state(flags[addr])
                assert condition(it>>4,flags[addr])==(char=="1")
            slots.append(dict(pc=addr,instruction=mnemonic,itstate=it,
                              expected=char=="1",observed_xpsr=flags.get(addr)))
            it=0 if it&7==0 else (it&0xe0)|((it<<1)&0x1f)
        assert it==0
        blocks.append(dict(pc=pc,xpsr=flags.get(pc),slots=slots))
    assert len(blocks)==10
    assert expected_skips==omitted
    assert len(records)=={"cpu":0,"cpu_flags":28,"cpu_hook":10}[d.name]
    return blocks


def system_checks(d, checks, vectors):
    original=[]
    cache=[]
    stack=[]
    frames=[]
    depth=0
    maximum=0
    for tag,a,b,c,t in struct.iter_unpack("<4IQ",(d/"events").read_bytes()):
        if tag==5:
            frames.append(dict(vector=a,pc=b,sp=c,depth=depth+1))
            depth+=1
            maximum=max(depth,maximum)
        elif tag==6:
            depth-=1
            assert depth>=0
        if tag in (20,21,22,23):
            if b==0xe000ed14:original.append((tag&1,t))
            if 0xe000ef50<=b<=0xe000ef74:cache.append((b,t))
            if tag in (20,22) and 0x2000f000<=b<0x20010000:
                stack.append((b,t))
    assert depth==0
    if d.name=="fault":
        assert vectors==[3,6]
        return dict(frames=frames)
    assert maximum==2
    assert frames[2]["sp"]==frames[1]["sp"]-32
    assert [x["vector"] for x in frames[:3]]==[11,11,14]
    assert sorted(vectors[3:5])==[14,15] and vectors[5:]==[11,14]
    assert original==[(0,0),(1,0x20000),(0,0),(1,0x10000),(0,0x10000)]
    assert cache==[(0xe000ef50,0),(0xe000ef60,0),(0xe000ef6c,0),
                   (0xe000ef74,0),(0xe000ef70,0x24000000)]
    # Look at explicit PendSV handler reads of the stacked PC and xPSR.
    assert stack[-2][0]==frames[-1]["sp"]+24 and stack[-1][0]==frames[-1]["sp"]+28
    return dict(frames=frames,ccr_read_write=original,maintenance_register_writes=cache,
                pended_in_it=dict(stacked_pc=stack[-2][1],stacked_xpsr=stack[-1][1],
                    stacked_itstate=state(stack[-1][1])))

