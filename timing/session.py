"""One-shot, file-based capture and replay worker. No GUI or device initialization."""
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import wave

SOURCE = Path(__file__).resolve().parents[1]
PACKAGED = hasattr(sys, "daisy_runtime")
ROOT = sys.daisy_root if PACKAGED else SOURCE
PRESETS = {
    "quick":    (5, 6, 8),
    "standard": (10, 12, 32),
    "detailed": (25, 30, 64),
    "custom":   (0, 10, 32),
}
MiB = 1 << 20
NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0)

def require(cond, why):
    if not cond:
        raise ValueError(why)

def digest(data):
    return hashlib.sha256(data).hexdigest()

def canonical(data):
    return json.dumps(data, ensure_ascii=True, sort_keys=True,
                      allow_nan=False, separators=(",", ":")).encode()

def atomic(path, obj):
    data=canonical(obj)
    require(len(data)<=16*MiB,"Analysis report exceeds 16 MiB. Reduce the capture duration.")
    tmp=None
    try:
        with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as f:
            tmp = Path(f.name)
            f.write(data)
        # A Windows reader may briefly have status.json open without delete sharing.
        for attempt in range(30):
            try:
                tmp.replace(path)
                break
            except PermissionError:
                if attempt==29:
                    raise
                time.sleep(.01)
    finally:
        if tmp is not None:
            tmp.unlink(missing_ok=True)

def bounded_file(value, suffix, limit):
    path = Path(value)
    require(path.is_absolute() and path.is_file() and path.suffix.lower()==suffix
            and 0 < path.stat().st_size <= limit, f"Choose a readable {suffix} file up to {limit//MiB} MiB.")
    return path

def child(args, cwd, *, env=None, timeout=120, renode=False):
    """Bound both pipes while preserving a diagnostic tail. Keep the monitor stdin open."""
    chunks = bytearray()
    err = bytearray()
    overflow = threading.Event()
    def drain(f, data, maximum, tail):
        with f:
            while block := f.read1(65536):
                if len(data)+len(block)>maximum:
                    if tail:
                        data.extend(block)
                        del data[:-maximum]
                        continue
                    overflow.set()
                    continue
                data.extend(block)
    with subprocess.Popen(args, cwd=cwd, env=env, creationflags=NO_WINDOW,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT if renode else subprocess.PIPE) as p:
        readers = [threading.Thread(target=drain, args=(p.stdout, chunks, 4*MiB if renode else 32*MiB, False))]
        if not renode:
            readers.append(threading.Thread(target=drain, args=(p.stderr, err, 8192, True)))
        for t in readers:
            t.start()
        try:
            p.wait(timeout)
        except BaseException:
            p.kill()
            p.wait()
            raise
        finally:
            for t in readers:
                t.join()
    require(not overflow.is_set(), "Worker output exceeds the bounded analysis limit.")
    if renode:
        require(not p.returncode and b"FINISHED" in chunks and b"[ERROR]" not in chunks,
                "Renode capture failed. "+bytes(chunks[-1200:]).decode("utf-8","replace"))
        return chunks.decode("utf-8", "replace").replace("\r","")
    require(not p.returncode, "Analyzer failed. "+err.decode("utf-8","replace")[-1200:])
    value = json.loads(chunks)
    require(type(value) is dict and value.get("schema")==2, "Incompatible analyzer output schema.")
    return value

class Lines:
    """Use Board for all pin mapping, validation, polarity and encoder scheduling."""
    def __init__(self):
        self.commands = []
        self.now = 0

    def digital(self, pad, level):
        self.commands.append(f"gpio{chr(65+pad//16)} OnGPIO {pad%16} {'true' if level else 'false'}")

    def analog(self, channel, value):
        percent = round(value * 1000000) / 10000
        self.commands.append(f"adc1.analog{channel} SetPercentage {percent:.4f}")

    def watch(self, pad):
        pass  # Input replay leaves PWM measurement to the normal Workbench.

    def advance(self, ns):
        self.now += ns
        self.commands.append(f'emulation RunFor "{ns/1e9:.9f}"')

def controls(req, ms):
    from hardware.board import Board
    hw = req.get("hardware") or {"version":1,"controls":[]}
    values = req.get("values") or {}
    events = req.get("events") or []
    require(type(events) is list and len(events)<=1024 and isinstance(values,dict), "Invalid input sequence.")
    pins = Lines()
    board = Board(pins,hw)
    for key,value in values.items():
        board.schedule(key,value)
    board.apply()
    initial,pins.commands = pins.commands,[]
    board.replay(events)
    board.advance(round(ms*1e6))
    require(len(pins.commands)<=8192, "Too many hardware transitions.")
    return initial,pins.commands,dict(hardware=hw,values=values,events=events,
        events_sha256=digest(canonical(events)),state_sha256=digest(canonical([hw,values])),
        pending_edges_after_window=len(board.pending))

def stimulus(value):
    if value=="demo":
        from desktop_host import stimulus as existing_clip
        return ((sys.daisy_runtime.parent/"resources/demo.pcm").read_bytes() if PACKAGED else existing_clip()), "workbench demo"
    if value in (None, "", "test"):
        return None,"fixed stereo test"
    if value=="silence":
        return bytes(4800*4),"silence"
    wav = bounded_file(value,".wav",256*MiB)
    with wave.open(str(wav),"rb") as f:
        require((f.getframerate(),f.getnchannels(),f.getsampwidth())==(48000,2,2),
                "Choose a 48 kHz stereo PCM16 WAV for analysis.")
        n = min(f.getnframes(),16384)
        data = f.readframes(n)
        require(n and len(data)==4*n, "Empty or truncated WAV.")
    return data,wav.name

def it_sites(folder):
    from profiling.thumb import predicate_sites
    return predicate_sites((folder/"input.elf").read_bytes())

def select_limits(req):
    preset = req.get("preset","quick").lower()
    require(preset in PRESETS, "Unknown capture preset.")
    count,ms,budget = PRESETS[preset]
    fields = dict(callbacks=count,ms=ms,budget=budget,warm_ms=200,ticks=10000000)
    for key in fields:
        if req.get(key) is not None:
            value=req[key]
            require(type(value) is int or key in ("ms","warm_ms") and type(value) is float,
                    "Invalid capture limit "+key)
            fields[key]=value
    require(0<=fields["warm_ms"]<=5000 and .000001<=fields["ms"]<=100
            and 1<=fields["ticks"]<=20000000 and 0<=fields["callbacks"]<=1000
            and 1<=fields["budget"]<=128, "Invalid capture limits.")
    return preset,fields

class StorageLimit(ValueError):
    """Keep recorder counters for the failed attempt, never pass dropped events to replay."""
    def __init__(self, data):
        super().__init__("Trace storage limit reached. Capture incomplete. Try a shorter window.")
        limits=data["limits"]
        self.details=dict(
            code="trace_storage", complete=False, observed_slots=data["observed_slots"],
            returns=data["returns"], raw_bytes=data["raw_bytes"], drops=data["drops"],
            callback_identified=bool(data["callback"]), budget_bytes=limits["max_bytes"],
        )
        # The desktop supports whole milliseconds. Never enlarge a smaller CLI limit.
        if limits["ms"] >= 1 and (limits["ms"] > 1 or limits["instructions"] > 1):
            self.details["retry"]=dict(
                preset="custom", ms=1, ticks=max(1,min(30000,limits["instructions"]//2)),
                callbacks=0, budget=min(8,limits["max_bytes"]//MiB),
            )

def capture(req,elf,work,trace,notify,identity,exe,partial,context=None):
    from acquire import observe, RENODE
    from hardware.session import private_config, temporary_env, monitor_temp
    from pack import pack
    preset,opts = select_limits(req)
    if context is not None and preset != "custom":
        # Bound the legacy diagnostics to one complete span. The survey
        # independently covers the full requested callback population.
        opts["callbacks"]=1
        opts["budget"]=max(opts["budget"],{"quick":32,"standard":64,"detailed":96}[preset])
    if not PACKAGED:
        for name in ("platforms","audio","scripts","peripherals","timing"):
            (work/name).mkdir()
            for p in (ROOT/name).iterdir():
                if p.suffix in (".resc",".repl",".cs"):
                    shutil.copyfile(p,work/name/p.name)
    d = work/"capture"
    initial,commands,metadata = controls(req,opts["ms"])
    pcm,label=stimulus(req.get("input"))
    wanted=opts["callbacks"]
    callback=req.get("callback")
    metadata.update(firmware_filename=elf.name,preset=preset,requested_callbacks=wanted,
                    input_name=label,mode="fresh",restart=True,events_origin="after warm-up")
    def run(commands):
        if context is None or not context:
            notify("capture","Starting a separate Renode instance and recording firmware execution.")
        (d/"capture.resc").write_text("\n".join(["emulation SetAdvanceImmediately true",*commands,
            'echo "FINISHED"',"quit",""]),encoding="utf-8")
        with monitor_temp(work) as temp:
            args=[RENODE,*private_config(temp),"--disable-xwt","--plain","--console","-e","include @capture/capture.resc"]
            return child(args,work,env=temporary_env(temp),renode=True)
    opts["instructions"]=opts.pop("ticks")
    board=req.get("board","seed3")
    require(board in ("seed3","seed2-dfm"),"Unsupported board.")
    desktop=dict(workspace=work,metadata=metadata,initial=initial,commands=commands,pcm=pcm,run=run,probe=it_sites)
    data=observe(elf,d,board=board,mode="full",callback=callback,**opts,desktop=desktop)
    require(data["firmware"]["sha256"]==identity, "Firmware changed while preparing capture.")
    if data["reason"]=="storage" or data["drops"]:
        failure=StorageLimit(data)
        # A recorder stop at a block boundary can be a lossless prefix. A mid-event
        # stop, a counter mismatch or an invalid dictionary is never replayable.
        if not data["drops"] and data["observed_slots"] and not partial.exists():
            try:
                packed=pack(d,trace)
                require(packed["complete"],"Unreconciled event counters.")
                checked=child([exe,"validate",trace,"--elf",elf],work)
                require(checked.get("valid_stream") is True, "Invalid event prefix.")
                prefix_sha=digest_file(trace)
                with trace.open("rb") as src, partial.open("xb") as dst:
                    try:
                        shutil.copyfileobj(src,dst)
                        dst.flush()
                    except Exception:
                        dst.close()
                        partial.unlink(missing_ok=True)
                        raise
                failure.details["prefix_sha256"]=prefix_sha
            except (ValueError, OSError, subprocess.SubprocessError, AssertionError, KeyError):
                # Keep the bounded recorder statistics even if a prefix cannot be saved.
                failure.details["prefix_unavailable"]=True
        raise failure
    notify("decode","Checking ARM encodings and reconstructing conditional execution.")
    packed=pack(d,trace)
    require(packed["complete"], "Incomplete trace. Reduce the duration or increase the storage budget.")
    if context is not None:
        context.update(opts=opts,desktop=dict(desktop,legacy=data,controls30=controls))
    return data

def worker(path):
    request=Path(path).resolve(strict=True)
    job=request.parent
    def status(phase,message,state="running",**details):
        atomic(job/"status.json",dict(schema=1,phase=phase,state=state,message=message,**details))
    phase="prepare"
    def notify(next_phase,message):
        nonlocal phase
        phase=next_phase
        status(phase,message)
    try:
        require(request.stat().st_size<=2*MiB,"Request is too large.")
        req=json.loads(request.read_text(encoding="utf-8-sig"))
        require(isinstance(req,dict) and req.get("schema")==1,"Unsupported analysis request.")
        notify("prepare","Verifying inputs and preparing the analysis.")
        started=datetime.now(timezone.utc).isoformat()
        trace=job/"capture.dtrace"
        report=job/"report.json"
        require(not trace.exists() and not report.exists(),"Use an empty directory for each analysis.")
        if PACKAGED:
            exe=sys.daisy_runtime/"SeedTiming.exe"
        else:
            default=ROOT/"out/seedbench"/("SeedTiming.exe" if os.name=="nt" else "SeedTiming")
            exe=Path(req.get("analyzer") or default)
            require(exe.is_absolute() and exe.name==default.name
                    and exe.resolve().is_relative_to((ROOT/"out").resolve()), "Unrecognized analyzer path.")
        require(exe.is_file(),"SeedTiming is unavailable. Check the timing installation.")
        original=req.get("trace")
        needed=bounded_file(original,".dtrace",128*MiB).stat().st_size if original else select_limits(req)[1]["budget"]*MiB*3
        if req.get("m30") is True:needed=max(needed,512*MiB)
        require(shutil.disk_usage(job).free>=needed+48*MiB,"Insufficient space for analysis.")
        with tempfile.TemporaryDirectory(dir=ROOT if PACKAGED else job, ignore_cleanup_errors=True) as tmp:
            work=ROOT if PACKAGED else Path(tmp)
            sys.daisy_capture_dir=Path(tmp)
            sys.path.insert(0,str(Path(__file__).resolve().parent))
            from acquire import inspect
            from desktop_host import firmware
            elf=firmware(req["elf"]) if req.get("elf") else None
            if elf:bounded_file(elf,".elf",32*MiB)
            identity=inspect(elf.read_bytes())["sha256"] if elf else None
            expected=req.get("expected") or req.get("sha256")
            require(not expected or identity is None or expected==identity,"Loaded firmware has changed.")
            staged=Path(tmp)/"trace.dtrace"
            context={} if req.get("m30") is True and not original else None
            if original:
                shutil.copyfile(original,staged)
            else:
                require(elf is not None,"Load an ARM firmware ELF before capturing.")
                capture(req,elf,work,staged,notify,identity,exe,job/"partial.dtrace",context)
            flags=["--elf",elf] if elf else []
            profile=req.get("profile")
            if profile:
                require(isinstance(profile,dict),"Missing model assumptions.")
                settings=json.loads((ROOT/"timing/profiles/h750.json").read_bytes())
                settings.update(profile)
                cfg=Path(tmp)/"profile.json"
                atomic(cfg,settings)
                flags+=["--profile",cfg]
            notify("analyze","Validating the trace and simulating execution.")
            focus=req.get("focus")
            focus_flags=[]
            if focus is not None:
                require(type(focus) is int and 0<=focus<2**32,"Invalid callback focus.")
                focus_flags=["--callback",str(focus)]
            r=child([exe,"inspect",staged,*flags,*focus_flags],work)
            require(isinstance(r.get("eligibility",{}).get("cost",{}).get("available"),bool)
                    and r.get("eligibility",{}).get("hardware",{}).get("available") is False
                    and isinstance(r.get("callback",{}).get("samples"),list),
                    "Incomplete report. Install matching timing tools.")
            h=r["trace"]
            require(h["complete"] and not h["drops"] and h["firmware"]["sha256"]==r["firmware"]
                    and (identity is None or identity==r["firmware"])
                    and (not expected or expected==r["firmware"]), "Capture and firmware do not match.")
            with staged.open("rb") as f:
                prefix=f.read(12)
                length=int.from_bytes(prefix[8:],"little")
                require(prefix[:8]==b"DTRACE1\n" and 0<length<=16*MiB,"Invalid trace header.")
                hdr=json.loads(f.read(length))
            symbols=hdr.get("symbols",[])
            session=dict(h.get("session") or {})
            session.update(mode="replay" if original else "fresh",limits=h["limits"],
                input_sha256=h["stimulus_sha256"],symbols=symbols,trace_sha256=digest_file(staged),
                focus=focus,captured_utc=None if original else started,
                analyzed_utc=datetime.now(timezone.utc).isoformat(),analyzer_sha256=digest_file(exe))
            session.setdefault("firmware_filename",elf.name if elf else None)
            r["session"]=session
            if req.get("sensitivity",True):
                notify("sensitivity","Comparing model assumptions on the same trace.")
                r["sensitivity"]=child([exe,"sensitivity",staged,*flags],work)
                require(r["sensitivity"]["firmware"]==r["firmware"],"Sensitivity identity mismatch.")
            if context is not None:
                from calibrated30 import process, unsupported
                try:
                    calexe=exe.with_name("SeedTiming-M30"+exe.suffix)
                    r["m30"]=process(elf,work,req,context["opts"],context["desktop"],notify,calexe,r)
                    require(digest_file(elf)==identity,"The firmware changed during profiling.")
                except (ValueError,KeyError,OSError,TypeError,ArithmeticError,RuntimeError,AssertionError,subprocess.SubprocessError) as err:
                    r["m30"]=unsupported(str(err) or "Incomplete observation. Retry a shorter window.")
            notify("save","Saving the analysis and trace.")
            with staged.open("rb") as a, trace.open("xb") as b:
                shutil.copyfileobj(a,b)
            atomic(report,r)
        if h["reason"]=="storage":
            status("complete","Partial analysis only. Trace stopped at the storage limit.","done",storage_limited=True)
        else:
            status("complete","Analysis ready.","done")
        return 0
    except Exception as ex:
        message=(str(ex) or type(ex).__name__)[:1400]
        try:
            status(phase,message,"error",**(ex.details if isinstance(ex,StorageLimit) else {}))
        except OSError:
            print("Unable to write job status. Check the output directory and available space.",file=sys.stderr)
        return 2

def digest_file(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f,"sha256").hexdigest()

def main():
    if len(sys.argv)!=2:
        raise SystemExit("Expected one analysis request file.")
    raise SystemExit(worker(sys.argv[1]))

if __name__=="__main__":
    main()
