"""Create bare-metal probes and run isolated execution and oracle passes."""
from pathlib import Path
import argparse
import json
import os
import re
import struct
import subprocess
import sys
import tempfile

here=Path(__file__).resolve().parent
root=here.parents[1]
out=root/"out/m23/fixtures"
out.mkdir(parents=True,exist_ok=True)
sys.path[:0]=[str(root/"timing"),str(out/"unicorn-local")]
from acquire import observe,execute,EVENT,sha
from pack import pack
import cases
import oracles
tempfile.tempdir=os.environ["TMP"]=os.environ["TEMP"]=str(out/"tmp")
Path(tempfile.tempdir).mkdir(exist_ok=True)

RESULT=0x24070000
BUDGET={"cpu":0.005,"memory":0.04,"system":0.005,"fault":0.002}
def run(tool,*args,cwd):
    return subprocess.check_output(["arm-none-eabi-"+tool,*args],cwd=cwd,text=True)

def compile_elf(group,d):
    if group=="cpu":tests=[*cases.integer(),*cases.fp()]
    else:tests=list(getattr(cases,group)())
    header="""
.syntax unified
.thumb
.cpu cortex-m7
.fpu fpv5-d16
.section .vectors,"a"
.word 0x20010000, reset
.word unhandled, handler_fault, unhandled, unhandled, handler_fault
.rept 4
.word unhandled
.endr
.word handler_svc, unhandled, unhandled, handler_pend, handler_tick
.text
.global reset
.thumb_func
reset:
 ldr r0,=0xe000ed88
 mov r1,#0xf00000
 str r1,[r0]
 dsb
 isb
.global probes
probes:
 ldr r10,=0x24070000
"""
    manifest=[]
    for i,(name,body,result) in enumerate(tests):
        header+=f"""
.global probe_{name}
.thumb_func
probe_{name}:
 {body}
.size probe_{name}, .-probe_{name}
 str r0,[r10,#{i*4}]
"""
        manifest.append(dict(name=name,address=RESULT+i*4,expected=result&0xffffffff))
    header+="""
.global finish
finish: b finish
unhandled: b unhandled
.ltorg
"""
    if group in ("system","fault"):
        header+=cases.handlers
    else:
        header+="""
.thumb_func
handler_fault:
.thumb_func
handler_svc:
.thumb_func
handler_pend:
.thumb_func
handler_tick:
 b unhandled
"""
    if group=="memory":
        header+="""
.section .itcm,"ax"
.thumb_func
in_itcm:
 movs r0,#51
 bx lr
.section .xip,"ax"
.thumb_func
in_qspi:
 movs r0,#87
 bx lr
"""
    (d/"fixture.S").write_text(header)
    run("gcc","-c","-mthumb","-mcpu=cortex-m7","fixture.S","-o","fixture.o",cwd=d)
    run("ld","-T",here/"fixture.ld","fixture.o","-o","fixture.elf",cwd=d)
    sym={line.split()[-1]:int(line.split()[0],16) for line in run("nm","fixture.elf",cwd=d).splitlines()}
    dis=run("objdump","-d","fixture.elf",cwd=d)
    (d/"disassembly.txt").write_text(dis)
    for case in manifest:case["pc"]=sym['probe_'+case["name"]]
    (d/"manifest.json").write_text(json.dumps(dict(checks=manifest,symbols=sym),indent=2))

def capture(group,d,conditional,flags):
    opts={}
    if conditional or flags:
        pcs=[]
        length=0
        for line in (d/"disassembly.txt").read_text().splitlines():
            m=re.match(r"^\s*([0-9a-f]+):\s+[0-9a-f]{4}(?: [0-9a-f]{4})?\s+(\w+)",line)
            if not m:continue
            if re.fullmatch("it[te]*",m[2]):
                length=len(m[2])-1
                pcs.append(int(m[1],16))
            elif length>0:
                length-=1
                if flags:pcs.append(int(m[1],16))
        opts["predicate_pcs"]=pcs
    observe(d/"fixture.elf",d,warm_ms=0,ms=BUDGET[group],**opts)
    target=d/"deflate.dtrace"
    if target.exists():target.unlink()
    print(pack(d,target))

def native(d):
    tmp=d/"native.trace"
    if tmp.exists():tmp.unlink()
    h=json.loads((d/"capture.json").read_bytes())
    prefix=(d/"session.resc").read_text().split("cpu StartTiming")[0].splitlines()
    prefix=[s for s in prefix if not any(k in s for k in ("@timing/","SetAdvanceImmediately","ConditionProbe","Predicate","WatchConditions"))]
    execute(d.relative_to(root/"out").as_posix()+"/compare",prefix+[
        f'cpu CreateExecutionTracingSynchronous "matching" "{tmp.as_posix()}" PC',
        'emulation RunFor "%.9f"'%(h["limits"]["ms"]/1000),"cpu DisableExecutionTracing"],timeout=60)

def unpack(d):
    h=json.loads((d/"capture.json").read_bytes())
    dictionary={}
    pc=[]
    mem=[]
    vectors=[]
    for tag,a,b,c,v in EVENT.iter_unpack((d/"events").read_bytes()):
        if tag==12:dictionary[a]=b
        if tag==1:
            for _ in range(b):
                pc.append(a)
                a+=dictionary[a]
        if tag in (22,23):mem.append((tag==23,b,c,v&((1<<(8*c))-1)))
        if tag==5:vectors.append(a)
    assert len(pc)==h["all_slots"]==h["observed_slots"]==h["end"]["counter"]-h["start"]["counter"] and h["drops"]==0
    return pc,mem,vectors

def unicorn(d,sym):
    import unicorn as uc
    from unicorn import arm_const as arm
    u=uc.Uc(uc.UC_ARCH_ARM,uc.UC_MODE_THUMB|uc.UC_MODE_MCLASS)
    u.ctl_set_cpu_model(arm.UC_CPU_ARM_CORTEX_M7)
    for base,length in [(0,0x10000),(0x8000000,0x20000),(0x20000000,0x20000),(0x24000000,0x80000),
        (0x30000000,0x48000),(0x38000000,0x10000),(0x38800000,0x1000),(0x90040000,0x1000)]:
        u.mem_map(base,length)
    for i in range(4):
        u.mem_map(0xc0000000+i*(1<<24),0x4000)
    elf=(d/"fixture.elf").read_bytes()
    for i in range(struct.unpack_from("<H",elf,44)[0]):
        typ,off,addr,_,size,*_=struct.unpack_from("<8I",elf,struct.unpack_from("<I",elf,28)[0]+i*32)
        if typ==1:u.mem_write(addr,elf[off:off+size])
    u.reg_write(arm.UC_ARM_REG_SP,0x20010000)
    u.reg_write(arm.UC_ARM_REG_C1_C0_2,0xf00000)
    u.reg_write(arm.UC_ARM_REG_FPEXC,1<<30)
    pc=[]
    mem=[]
    def code(machine,addr,n,user):
        pc.append(addr)
    def access(machine,op,addr,n,x,user):
        write=op==uc.UC_MEM_WRITE
        value=x&((1<<(8*n))-1) if write else int.from_bytes(machine.mem_read(addr,n),"little")
        mem.append((write,addr,n,value))
    u.hook_add(uc.UC_HOOK_CODE,code)
    u.hook_add(uc.UC_HOOK_MEM_READ|uc.UC_HOOK_MEM_WRITE,access)
    try:
        if "probe_double_mul" in sym:
            # Unicorn 2.1.4's Cortex-M7 rejects VMOV.F64. These two probes are
            # entirely excluded from the Unicorn path and independently checked
            # against bit-exact expected D/S values on Renode.
            u.emu_start(sym["probes"]|1,sym["probe_double_mul"],count=20000)
            u.emu_start(sym["probe_fp_nan_number"]|1,sym["finish"],count=20000)
        else:
            u.emu_start(sym["probes"]|1,sym["finish"],count=20000)
    except uc.UcError as e:
        print("unicorn stop",str(e),hex(u.reg_read(arm.UC_ARM_REG_PC)))
        raise
    return pc,mem

def verify(group,d):
    manifest=json.loads((d/"manifest.json").read_bytes())
    checks=manifest["checks"]
    sym=manifest["symbols"]
    pc,mem,vectors=unpack(d)
    pc_native=[int(line,16) for line in (out/group/"native.trace").read_text(encoding="utf-8-sig").splitlines()]
    mismatches=[(i,a,b) for i,(a,b) in enumerate(zip(pc,pc_native)) if a!=b]
    print(group,"PC lengths",len(pc),len(pc_native),"mismatch",mismatches[:1],"entries",vectors)
    for c in checks:
        vals=[v for wr,addr,n,v in mem if wr and addr==c["address"]]
        c["observed"]=vals
        c["pass"]=vals==[c["expected"]] and pc.count(c["pc"])>0
        if not c["pass"]:print("unexpected",c)
    result=dict(group=group,checks=checks,slots=len(pc),native_slots=len(pc_native),
                native_match=pc==pc_native,native_mismatches=len(mismatches)+abs(len(pc)-len(pc_native)),
                pc_sha256=sha(b"".join(struct.pack("<I",x) for x in pc)),vectors=vectors,
                elf_sha256=sha((d/"fixture.elf").read_bytes()),trace_sha256=sha((d/"deflate.dtrace").read_bytes()))
    if group in ("cpu","memory"):
        upc,umem=unicorn(d,sym)
        rpc=pc[pc.index(sym["probes"]):pc.index(sym["finish"])]
        # Match exactly the same code interval. Both machines perform a
        # different startup sequence. Unicorn begins after CPACR initialization.
        spans=[(sym["probes"],sym["finish"])]
        if group=="cpu":
            spans=[(sym["probes"],sym["probe_double_mul"]),(sym["probe_fp_nan_number"],sym["finish"])]
            rpc=[x for x in rpc if any(a<=x<b for a,b in spans)]
        mem=[(tag==23,addr,n,value&((1<<(8*n))-1))
             for tag,ip,addr,n,value in EVENT.iter_unpack((d/"events").read_bytes())
             if tag in (22,23) and any(a<=ip<b for a,b in spans)]
        skipped=[]
        j=0
        for p in rpc:
            if j<len(upc) and p==upc[j]:j+=1
            else:skipped.append(p)
        print("PCs",len(upc),len(rpc),len(skipped),skipped[:10])
        print("memory",len(mem),len(umem),mem==umem)
        if mem!=umem:
            print("mismatches",[(a,b) for a,b in zip(mem,umem) if a!=b][:5])
        result.update(unicorn_slots=len(upc),renode_region_slots=len(rpc),unicorn_memory=len(umem),
                      renode_memory=len(mem),unicorn_memory_equal=mem==umem,omitted=skipped,
                      unicorn_positions_matched=j)
        assert j==len(upc) and len(skipped)==len(rpc)-len(upc)
        assert mem==umem
        if group=="cpu":
            info=json.loads((d/"capture.json").read_bytes())
            result["it_blocks"]=oracles.cpu_checks(d,info.get("predicates",[]),skipped)
            if d!=out/group:
                assert result["elf_sha256"]==sha((out/group/"fixture.elf").read_bytes())
                assert unpack(out/group)==unpack(d)
        else:assert not skipped
    else:
        result["exception_checks"]=oracles.system_checks(d,checks,vectors)
    assert pc==pc_native
    assert [x["name"] for x in checks if not x["pass"]]==(["cache_enable_readback"] if group=="system" else [])
    (d/"result.json").write_text(json.dumps(result,indent=2))
    return result

def main():
    arg=argparse.ArgumentParser()
    arg.add_argument("groups",nargs="*",default=list(BUDGET))
    arg.add_argument("--steps",default="build,capture,native,verify")
    mode=arg.add_mutually_exclusive_group()
    mode.add_argument("--conditional",action="store_true",help="Sample IT addresses only")
    mode.add_argument("--flags",action="store_true",help="Also sample governed addresses")
    a=arg.parse_args()
    if a.conditional or a.flags:
        assert a.groups==["cpu"],"Conditional checks require cpu only"
    for group in a.groups:
        if group not in BUDGET:raise ValueError("unknown fixture")
        d=out/(group+("_hook" if a.conditional else "_flags" if a.flags else ""))
        d.mkdir(exist_ok=True)
        for step in a.steps.split(","):
            if step=="build":compile_elf(group,d)
            elif step=="capture":capture(group,d,a.conditional,a.flags)
            elif step=="native" and (a.conditional or a.flags):continue
            elif step=="native":native(d)
            elif step=="verify":verify(group,d)
            else:raise ValueError(step)
    if "verify" in a.steps:
        results={}
        for name in list(BUDGET)+["cpu_hook","cpu_flags"]:
            f=out/name/"result.json"
            if f.is_file():
                result=json.loads(f.read_bytes())
                if result["elf_sha256"]==sha((f.parent/"fixture.elf").read_bytes()):
                    results[name]=result
        core=[results[x] for x in BUDGET if x in results]
        n=sum(len(r["checks"]) for r in core)
        passed=sum(c["pass"] for r in core for c in r["checks"])
        summary=dict(schema=1,cases=n,passed=passed,failed=n-passed,
                     slots=sum(r["slots"] for r in core),
                     native_mismatches=sum(r["native_mismatches"] for r in core),
                     unicorn_memory_equal=sum(r.get("unicorn_memory",0) for r in core if r.get("unicorn_memory_equal")),
                     unicorn_positions_matched=sum(r.get("unicorn_positions_matched",0) for r in core),
                     groups=results)
        (out/"summary.json").write_text(json.dumps(summary,indent=2))
        print({k:v for k,v in summary.items() if k!="groups"})

if __name__=="__main__":main()
