"""Capture-time dictionary construction and lossless packaging. No firmware changes."""
from acquire import *
import capstone
from capstone import arm
import itertools
import re
import zlib

MAGIC = b"DTRACE1\n"
def classify(op,args):
    m=op.split(".")[0]
    if m.startswith("it"): return "predicate"
    if m in ("bl","blx"): return "call"
    if (m=="bx" and args=="lr") or (m.startswith(("pop","ldm")) and "pc" in args):return "return"
    if m in ("b","bx","cbz","cbnz","tbb","tbh") or re.fullmatch(r'b(eq|ne|lt|gt|le|ge|mi|pl|cs|cc|hs|lo|hi|ls|vs|vc|al)',m):return "branch"
    if m in ("dsb","isb","dmb"):return "barrier"
    if m in ("svc","wfi","wfe","bkpt","cpsid","cpsie","mrs","msr","cps"):return "system"
    if m.startswith(("ldrex","strex","clrex")):return "exclusive"
    if m in ("push","pop","vpush","vpop"):return "stack"
    if m.startswith(("ldm","stm","vldm","vstm")):return "multiple"
    if m.startswith(("ldr","vldr")):return "load"
    if m.startswith(("str","vstr")):return "store"
    if m.startswith(("vmla","vmls","vfma","vfms","vnm","vfnm")):return "fmac"
    if m.startswith("vmul"):return "fmul"
    if m in ("vdiv","vsqrt"):return m[1:]+"fp"
    if m.startswith("vcvt"):return "convert"
    if m.startswith(("vcmp","vmrs","vmsr")):return "comparefp"
    if m in ("vadd","vsub","vabs","vneg","vmov"):return "float"
    if m in ("udiv","sdiv"):return "divide"
    if m.startswith(("mla","mls","sml","uml")):return "mac"
    if m.startswith(("mul","smul","umul")):return "multiply"
    if m.startswith(("ssat","usat","qadd","qsub","uq")):return "saturate"
    if re.match(r'^(u|s|sh|uh)(add|sub|asx|sax)(8|16)$',m) or m in ("sel","pkhbt","pkhtb","usad8"):return "simd"
    if m.startswith(("lsl","lsr","asr","ror","rrx")):return "shift"
    if m.startswith(("and","eor","orr","orn","bic","mvn","tst","teq")):return "logical"
    if m.startswith(("add","sub","mov","rsb","cmp","cmn","adc","sbc","ux","sx","bfi","bfc","ubfx","sbfx","rev","rbit","clz","adr","nop")):return "integer"
    return "unknown"

def regs(ins,ls):
    out=set()
    for i in ls:
        s=ins.reg_name(i)
        if re.fullmatch(r'd\d+',s):
            n=int(s[1:])*2
            out.update([f"s{n}",f"s{n+1}"])
        elif s and s!="pc":out.add(s)
    return sorted(out)

def disassemble(folder):
    tool=(sys.daisy_runtime/"binutils/arm-none-eabi-objdump.exe" if hasattr(sys,"daisy_runtime")
          else ROOT/".deps/gcc-arm-none-eabi-10-2020-q4-major/bin"/("arm-none-eabi-objdump.exe" if os.name=="nt" else "arm-none-eabi-objdump"))
    import threading
    limit=64*1024*1024
    with subprocess.Popen([tool,"-d","input.elf"],cwd=folder,stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,
                          creationflags=getattr(subprocess,"CREATE_NO_WINDOW",0)) as proc:
        timer=threading.Timer(20,proc.kill)
        timer.start()
        try:
            data=bytearray()
            while chunk:=proc.stdout.read(65536):
                if len(data)+len(chunk)>limit:
                    proc.kill()
                    raise ValueError("ELF disassembly exceeds 64 MiB.")
                data.extend(chunk)
            if proc.wait():
                raise ValueError("ARM disassembly failed or exceeded the 20 second limit.")
        finally:
            timer.cancel()
    return data.decode("utf-8",errors="replace")

def dictionary(folder,header):
    data=(folder/"input.elf").read_bytes()
    if inspect(data)!=header["firmware"]:raise ValueError("firmware fingerprint mismatch")
    codec=capstone.Cs(capstone.CS_ARCH_ARM,capstone.CS_MODE_THUMB|capstone.CS_MODE_MCLASS|capstone.CS_MODE_V8)
    codec.detail=True
    segments=[]
    for i in range(struct.unpack_from("<H",data,44)[0]):
        typ,pos,va,pa,n,_,flags,_=struct.unpack_from("<8I",data,struct.unpack_from("<I",data,28)[0]+32*i)
        if typ==1 and flags&1:segments.append((va,data[pos:pos+n]))
    gnu={}
    text=disassemble(folder)
    for line in text.splitlines():
        match=re.match(r"^\s*([0-9a-f]+):\s+([0-9a-f]{4})(?: ([0-9a-f]{4}))?\s+([a-z][.\w]*)",line)
        if match:gnu[int(match[1],16)]=(4 if match[3] else 2,match[4])
    table={}
    count=0
    with (folder/"events").open("rb") as f:
        for chunk in iter(lambda:f.read(24*8192),b""):
            for tag,addr,width,code,v in EVENT.iter_unpack(chunk):
                count+=1
                if tag==13: raise ValueError(f"unsupported executable mapping {addr:#x}")
                if tag!=12:continue
                if addr in table:
                    if table[addr]["code"]!=code:raise ValueError("code changed")
                    continue
                raw=code.to_bytes(width,"little")
                if not any(va<=addr and blob[addr-va:addr-va+width]==raw for va,blob in segments):
                    raise ValueError(f"code differs from ELF at {addr:#x}")
                ins=next(codec.disasm(raw,addr,count=1),None)
                if ins and ins.size!=width: raise ValueError("Capstone Thumb width mismatch")
                if not ins:
                    op,args,reads,writes="unknown","",[],[]
                else:
                    op,args=ins.mnemonic,ins.op_str
                    r,w=ins.regs_access()
                    reads,writes=regs(ins,r),regs(ins,w)
                    if ins.update_flags and "cpsr" not in writes:writes.append("cpsr")
                    if ins.cc not in (arm.ARM_CC_AL,arm.ARM_CC_INVALID) and "cpsr" not in reads:reads.append("cpsr")
                family=classify(op,args)
                if family=="comparefp" and op.startswith("vcmp"):writes.append("fpscr")
                if op.startswith("vmrs"):reads.append("fpscr")
                ref=gnu.get(addr)
                if ref and ref[0]!=width: raise ValueError(f"GNU width mismatch at {addr:#x}")
                table[addr]=dict(pc=addr,size=width,code=code,op=op,args=args,kind=family,
                    read=sorted(set(reads)),write=sorted(set(writes)),gnu=ref[1] if ref else None)
    if count!=header["records"]:raise ValueError("raw event count")
    return list(table.values())

def align_conditions(folder,h):
    # AddHook stays installed until RunFor ends, after a callback or slot limit.
    # Verify every retained pre-IT sample against the executed prefix first.
    samples=h.get("predicates")
    if not samples or h["reason"] not in ("instructions","callbacks","storage"):return
    ops={ins["pc"]:ins for ins in h["ops"]}
    starts={}
    used=0
    with (folder/"events").open("rb") as f:
        for chunk in iter(lambda:f.read(EVENT.size*8192),b""):
            for tag,pc,count,_,_ in EVENT.iter_unpack(chunk):
                if tag!=1:continue
                key=pc,count
                if key not in starts:
                    sites=[]
                    for _ in range(count):
                        ins=ops[pc]
                        if ins["kind"]=="predicate":sites.append(pc)
                        pc+=ins["size"]
                    starts[key]=sites
                for site in starts[key]:
                    if used>=len(samples) or samples[used][0]!=site:
                        raise ValueError("Pre-IT observations do not match recorded instructions.")
                    used+=1
    h["session"]["post_limit_condition_samples"]=len(samples)-used
    h["predicates"]=samples[:used]

def pack(folder,target,encoding="deflate"):
    if not hasattr(sys, "daisy_runtime"):
        import psutil
    t=time.perf_counter()
    h=json.loads((folder/"capture.json").read_text())
    h["ops"]=dictionary(folder,h)
    if "session" in h:align_conditions(folder,h)
    h["symbols"]=json.loads((folder/"symbols.json").read_text())
    h["decoder"]="capstone "+capstone.__version__
    h["encoding"]=encoding
    h["gnu_width_checks"]=sum(x["gnu"] is not None for x in h["ops"])
    h["complete"]=not h["drops"] and h["all_slots"]==h["end"]["counter"]-h["start"]["counter"]
    if encoding not in ("raw","deflate"):raise ValueError("unknown encoding")
    # Zero host-only footer fields. Never export measured durations as target time.
    compressor=zlib.compressobj(3)
    digest=hashlib.sha256()
    with tempfile.TemporaryFile(dir=TMP) as stream, (folder/"events").open("rb") as inp:
        while chunk:=inp.read(EVENT.size*8192):
            if inp.tell()==h["raw_bytes"]:
                assert EVENT.unpack(chunk[-24:])[0]==60
                chunk=chunk[:-24]+EVENT.pack(60,0,0,0,0)
            digest.update(chunk)
            stream.write(chunk if encoding=="raw" else compressor.compress(chunk))
        if encoding=="deflate":stream.write(compressor.flush())
        h.update(payload_bytes=stream.tell(),events_sha256=digest.hexdigest())
        hbytes=json.dumps(h,separators=(",",":"),sort_keys=True).encode()
        size=len(hbytes)+44+stream.tell()
        if size>h["limits"]["max_bytes"]: raise ValueError("budget too small for trace plus dictionary")
        stream.seek(0)
        check=hashlib.sha256()
        with target.open("xb") as dest:
            for block in itertools.chain([MAGIC+struct.pack("<I",len(hbytes))+hbytes],iter(lambda:stream.read(65536),b"")):
                dest.write(block)
                check.update(block)
            dest.write(check.digest())
    host=None if hasattr(sys, "daisy_runtime") else psutil.Process().memory_info()
    return dict(path=target.name,encoding=encoding,bytes=size,events=h["records"],raw=h["raw_bytes"],
                payload=h["payload_bytes"],dictionary=len(hbytes),pack_s=time.perf_counter()-t,
                pack_peak_or_rss=getattr(host,"peak_wset",host.rss) if host else None,firmware=h["firmware"]["sha256"],
                gnu=h["gnu_width_checks"],unique=len(h["ops"]),complete=h["complete"])

if __name__=="__main__":
    for name in sys.argv[1:]:
        d=OUT/"runs"/name
        for fmt in ["deflate","raw"]:
            target=d/(fmt+".dtrace")
            if not target.exists():print(pack(d,target,fmt))
