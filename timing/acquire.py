"""Bounded offline capture. Importing this module never starts a machine."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import time

ROOT = getattr(sys,"daisy_root",Path(__file__).resolve().parents[1])
OUT = getattr(sys,"daisy_capture_dir", ROOT / "out/m22")
OUT.mkdir(exist_ok=True, parents=True)
TMP = OUT / "tmp"
TMP.mkdir(exist_ok=True)
# Keep the caller's temp fallback for Windows translation libraries when
# the analysis job itself lives under a non-ASCII checkout.
if os.name != "nt" or str(TMP.resolve()).isascii():
    tempfile.tempdir = str(TMP)
if not hasattr(sys,"daisy_runtime"):
    sys.path[:0] = [str(ROOT/".deps/m22tools"), str(ROOT/"scripts"), str(ROOT)]
from run import execute
from build import RENODE
from check_elf import handoff, inspect
from profiling import memory, cpu, monitors

EVENT = struct.Struct("<4IQ")
MODES = ("disabled","summary","branch","memory","cache","interrupt","full")
def sha(data):
    return hashlib.sha256(data).hexdigest()

def state(events,tag):
    rows={k:[] for k in range(4)}
    for t,a,b,c,d in events:
        if 0 <= t-tag < 4:
            rows[t-tag].append((a,b,c,d))
    pc,sp,rate,count=rows[0][0]
    under,over,slots,ns=rows[1][0]
    return dict(pc=pc,sp=sp,slot_hz=rate,counter=count,virtual_ns=ns,slots=slots,
        under=under,over=over,dma=[dict(words=b,length=c,errors=d) for a,b,c,d in rows[2]],
        registers={hex(a):b for a,b,_,_ in rows[3]})

def observe(elf,folder,board="seed3",mode="full",warm_ms=200,ms=3,callback=None,
            instructions=10000000,callbacks=0,budget=32,region=None,channel=None,legacy=False,predicate_pcs=None,desktop=None):
    if desktop is None:
        import psutil
    # Windows may spell TEMP using an 8.3 profile alias. Compare canonical
    # names on both sides, keeping the original workspace spelling for Renode.
    folder=folder.resolve()
    workspace=(desktop["workspace"] if desktop else ROOT).resolve(strict=True)
    path=folder.relative_to(workspace).as_posix()
    folder.mkdir(exist_ok=True,parents=True)
    data=elf.read_bytes()
    identity=inspect(data)
    image=folder/"input.elf"
    image.write_bytes(data)
    assert image.read_bytes()==data
    if not (0<=warm_ms<=5000 and 0<ms<=100 and 1<=instructions<=20000000 and
            0<=callbacks<=1000 and 1<=budget<=128):
        raise ValueError("Invalid capture limits")
    meta=memory.analyze(image)
    funcs=cpu.functions(meta)
    cb=cpu.callback_address(funcs,callback)
    if callbacks and not cb:
        if desktop and callback is None:
            callbacks=0  # No unique symbol. Keep the time, instruction and byte limits.
        else:
            raise ValueError("No unique callback, select a symbol or use a time bound")
    if desktop:
        desktop["metadata"]["callback_identified"]=bool(cb)
    lo,hi=0,2**32
    if channel:
        lo=cpu.callback_address(funcs,channel)
        hi=lo+funcs[lo]["size"]
    elif region:
        lo,hi=[int(x,0) for x in region.split(":")]
    if not 0<=lo<hi<=2**32:
        raise ValueError("invalid PC interval")
    reset={"seed3":"seed3","seed2-dfm":"reset"}[board]
    init=handoff(data)
    raw=folder/"events"
    raw.write_bytes(b"")
    # Independent channels, fixed samples. No host processing of output.
    sample=b"".join(struct.pack("<hh",i*179%18001-9000,4000-i*73%8001) for i in range(4800))
    if desktop and desktop["pcm"] is not None:
        sample=desktop["pcm"]
    (folder/"adc").write_bytes(sample)
    (folder/"dac").write_bytes(b"")
    script=[f"$elf=@{path}/input.elf",f"include @platforms/{reset}.resc",*init,
            "include @peripherals/H750Adc.cs","machine LoadPlatformDescription @platforms/controls.repl",
            "include @timing/Recorder.cs","logLevel 2"]
    if desktop: script.extend(desktop["initial"])
    if warm_ms: script.append(f'emulation RunFor "{warm_ms/1000:.9f}"')
    script.append(f"sai.codec Open @{path}/adc 16384")
    if desktop and desktop["probe"]:
        predicate_pcs=desktop["probe"](folder)
    if predicate_pcs:
        (folder/"predicates").write_bytes(b"")
        (folder/"sites").write_text("".join(f"{x}\n" for x in sorted(set(predicate_pcs))))
        script.extend(["include @timing/ConditionProbe.cs",f"cpu WatchConditions @{path}/sites @{path}/predicates"])
    if legacy:
        if mode!="disabled": raise ValueError("legacy profiler requires separate observation run")
        (folder/"legacy").write_bytes(b"")
        (folder/"functions").write_text("".join(f"{a}\n" for a in funcs))
        script.extend(["include @profiling/Observer.cs",
            f"cpu BeginObservation true @{path}/functions {cb}","cpu WatchAudio sai dma1 dmamux"])
    script.extend([f"cpu StartTiming sai dma1 dmamux @{path}/events {cb} {instructions} {callbacks} {budget*1048576} {MODES.index(mode)} {lo} {hi}",
                   *(desktop["commands"] if desktop else [f'emulation RunFor "{ms/1000:.9f}"']),"cpu FinishTiming",f"sai.codec Save @{path}/dac"])
    if predicate_pcs: script.append("cpu FlushConditions")
    if legacy: script.append(f"cpu SaveObservation @{path}/legacy")
    script+=monitors.commands(monitors.MONITORS)
    host=[] if desktop else [p.info["name"] for p in psutil.process_iter(["name"]) if (p.info["name"] or "").lower().startswith(("vbox","virtualbox","renode","cargo","rustc"))]
    start=time.perf_counter()
    log=desktop["run"](script) if desktop else execute(path.removeprefix("out/")+"/session",script,timeout=70)
    wall=time.perf_counter()-start
    snapshots=monitors.snapshots(log,monitors.MONITORS)
    size=raw.stat().st_size
    with raw.open("rb") as f:
        first=list(EVENT.iter_unpack(f.read(100*24)))
        f.seek(max(0,size-100*24))
        last=list(EVENT.iter_unpack(f.read()))
    if not last or last[-1][0]!=60 or size>budget*1048576:
        raise ValueError("missing footer or storage budget exceeded")
    stop=[x for x in last if x[0]==30]
    if len(stop)!=1: raise ValueError("invalid termination")
    _,reason,returns,drops,slots=stop[0]
    a,b=state(first,40),state(last,50)
    if reason==0 and mode!="disabled" and slots!=b["counter"]-a["counter"]:
        print("COUNTER MISMATCH",slots,b["counter"]-a["counter"],flush=True)
    pcm=(folder/"dac").read_bytes()
    payload=dict(schema=1,board=board,mode=mode,emulator="Renode 1.17.1",producer="m22.1",
        firmware=identity,platform_sha256=sha((ROOT/"platforms/seed-common.repl").read_bytes()),
        capture_sha256=sha((ROOT/"timing/Recorder.cs").read_bytes()),handoff=bool(init),
        start=a,end=b,monitor=snapshots,callback=cb,all_slots=last[-2][-1],observed_slots=slots,returns=returns,
        reason=["duration","instructions","callbacks","storage"][reason],drops=drops,
        limits=dict(warm_ms=warm_ms,ms=ms,region=[lo,hi],max_bytes=budget*1048576,instructions=instructions,callbacks=callbacks),
        pcm_sha256=sha(pcm),pcm_bytes=len(pcm),nonzero_pcm=any(pcm),stimulus_sha256=sha(sample),
        records=size//24,raw_bytes=size)
    if desktop:
        payload["session"]=desktop["metadata"]
        payload["producer"]="m23.1"
    if predicate_pcs:
        payload["predicates"]=list(struct.iter_unpack("<II",(folder/"predicates").read_bytes()))
        payload["predicate_probe_sha256"]=sha((ROOT/"timing/ConditionProbe.cs").read_bytes())
    perf=dict(wall_s=wall,window_s=last[-1][-1]/1e7,host_tasks=host,renode_peak_bytes=last[-1][1]*1024)
    (folder/"capture.json").write_text(json.dumps(payload,indent=1))
    (folder/"host.json").write_text(json.dumps(perf))
    safe=[{k:s[k] for k in ("name","address","size","kind")} for s in meta["symbols"] if s["size"]]
    (folder/"symbols.json").write_text(json.dumps(safe))
    if not desktop: print(folder.name, mode,cb,slots,b["counter"]-a["counter"],b["slot_hz"],returns,size,perf,flush=True)
    return payload

if __name__=="__main__":
    name=sys.argv[1]
    observe(Path(sys.argv[2]),OUT/name,ms=2)
