"""Bounded two-pass translated-block survey and selected M30 callback traces."""
import hashlib
import json
import struct
import time
import zlib

import acquire as a
import pack
from profiling import thumb

ROW = struct.Struct("<IIIQHHIIIIIIQQ")
FIELDS = "index instructions blocks path interrupts vector arg input output proof rx slot_hz enter leave".split()
MIB = 1 << 20


def check(value, message):
    if not value:
        raise ValueError(message)


def read_rows(blob, count, total):
    check(len(blob) == count * ROW.size and 0 < count <= 30000,
          "Missing or incomplete audio callbacks. Check the symbol, warm-up and observation duration.")
    rows = []
    for values in ROW.iter_unpack(blob):
        r = dict(zip(FIELDS, values))
        check(r["index"] == len(rows) and 0 < r["blocks"] <= r["instructions"] <= 600000
              and r["leave"] - r["enter"] == r["instructions"] and r["leave"] <= total
              and (not rows or rows[-1]["leave"] <= r["enter"]),
              "Missing, partial or out-of-order callback.")
        rows.append(r)
    return rows


def compare(first, second):
    check(len(first) == len(second), "Replay diverged in completed callback count.")
    for i, (x, y) in enumerate(zip(first, second)):
        if x != y:
            fields = ", ".join(k for k in FIELDS if x[k] != y[k])
            raise ValueError(f"Replay diverged at callback {i} ({fields}). No substitute used.")


def check_audio(rows, state, legacy):
    words = state["dma"][1]["length"]
    arg = rows[0]["arg"]
    check(words > 0 and words % 4 == 0 and arg in (words//4, words//2)
          and all(r["vector"] in (27, 28) and r["arg"] == arg
                  and r["slot_hz"] == state["slot_hz"] > 0 for r in rows),
          "Unverified DMA interrupt, block size or sample rate.")
    if legacy:
        check(state["slot_hz"] == legacy["slot_hz"] and words == legacy["dma"][1]["length"],
              "Audio framing changed after the initial configuration check.")
    check(all(y["rx"]-x["rx"] == words//2 for x, y in zip(rows, rows[1:])),
          "DMA sequence gap or overlapping callbacks.")


def run_pass(root, image, desktop, opts, req, cb, sample, selected, sites, duration, level=3):
    folder = root / ("replay" if selected else "survey")
    folder.mkdir()
    work = desktop["workspace"].resolve()
    rel = folder.relative_to(work).as_posix()
    (folder/"adc").write_bytes(sample)
    for name in ["dac", "rows"]:
        (folder/name).write_bytes(b"")
    (folder/"selection").write_text("".join(f"{i}\n" for i in selected))
    (folder/"sites").write_bytes(sites)
    reset = {"seed3": "seed3", "seed2-dfm": "reset"}[req.get("board", "seed3")]
    warm = 0 if req.get("startup") else opts.get("warm_ms", 200)
    script = [f"$elf=@{root.relative_to(work).as_posix()}/input.elf",
              f"include @platforms/{reset}.resc", *a.handoff(image),
              "include @peripherals/H750Adc.cs", "machine LoadPlatformDescription @platforms/controls.repl",
              "include @timing/Survey30.cs", "logLevel 2", *desktop["initial"]]
    if warm:
        script.append(f'emulation RunFor "{warm/1000:.9f}"')
    budget = opts.get("budget", 64)*MIB
    script += [f"sai.codec Open @{rel}/adc 16384",
               f'cpu SurveyStart sai dma1 @{rel}/rows {cb} {req["observe"]} {budget} {level}',
               *desktop.get("start30", []), *desktop["commands"]]
    if duration:
        script.append(f'emulation RunFor "{duration:.9f}"')
    script += [*desktop.get("end30", []), "cpu SurveyEnd", f"sai.codec Save @{rel}/dac",
               *a.monitors.commands(a.monitors.MONITORS)]
    start = time.perf_counter()
    log = desktop["run"](script)
    wall = time.perf_counter()-start
    monitors = a.monitors.snapshots(log, a.monitors.MONITORS)
    events = list(a.EVENT.iter_unpack((folder/"status").read_bytes()))
    check(len(events) >= 3 and events[-1][0] == 60 and events[-2][0] == 61
          and events[-3][0] == 62, "Missing survey footer.")
    _, callback, dispatch, _, _ = events[-3]
    _, count, partial, recorded, total = events[-2]
    begin, end = a.state(events, 40), a.state(events, 50)
    check(recorded == level and (not level or end["counter"] - begin["counter"] == total)
          and end["virtual_ns"] > begin["virtual_ns"], "CPU counter mismatch or guest reset.")
    pcm = (folder/"dac").read_bytes()
    perf = dict(wall_s=wall, window_s=events[-1][-1]/1e7, peak_bytes=events[-1][1]*1024,
                partial=bool(partial), bytes=count*ROW.size, callbacks=count)
    first = a.state(events,70) if any(tag==70 for tag,*_ in events) else begin
    meta = dict(start=first,end=end,monitor=monitors,all_slots=end["counter"]-first["counter"],
                survey_origin=begin["counter"],callback=callback,dispatch=dispatch,
                pcm_sha256=a.sha(pcm),pcm_bytes=len(pcm),stimulus_sha256=a.sha(sample))
    return (read_rows((folder/"rows").read_bytes(), count, total) if level>=2 else []), meta, perf


def package(root, rows, selected, meta, budget):
    # Decode each unique PC once per immutable ELF and Thumb execution. Reject
    # changed bytes before sharing operand metadata across selected callbacks.
    folder = root/"replay"
    dictionary = {}
    wanted = {}
    for ix in selected:
        path = folder/f"{ix}.events"
        size = path.stat().st_size
        check(48 <= size <= budget and size % 24 == 0, "Invalid event stream.")
        pcs = set()
        count = 0
        with path.open("rb") as stream:
            for chunk in iter(lambda:stream.read(24*8192), b""):
                for tag, pc, n, op, extra in a.EVENT.iter_unpack(chunk):
                    if tag == 12:
                        key = n, op
                        check(dictionary.setdefault(pc,key)==key and len(dictionary) <= 65536,
                              "Code changed or exceeded the dictionary limit.")
                        pcs.add(pc)
                    elif tag == 1:
                        count += n
        check(count == rows[ix]["instructions"], "Trace and signature instruction counts disagree.")
        wanted[ix] = pcs
    with (root/"events").open("wb") as stream:
        for pc, (n, op) in dictionary.items():
            stream.write(a.EVENT.pack(12,pc,n,op,0))
    ops = {op["pc"]: op for op in pack.dictionary(root, dict(meta, records=len(dictionary)))}
    traces = {}
    remaining = budget
    for ix in selected:
        raw = (folder/f"{ix}.events").read_bytes()
        entry = a.EVENT.unpack_from(raw)
        exit_event = a.EVENT.unpack_from(raw, len(raw)-24)
        check(entry[0]==7 and entry[1]==meta["callback"] and exit_event[:2]==(8,entry[2]),
              "Selected callback boundary mismatch.")
        pred = list(struct.iter_unpack("<II", (folder/f"{ix}.it").read_bytes()))
        payload = zlib.compress(raw, 1)
        header = dict(meta, schema=1, producer="m30.1", mode="full", encoding="deflate",
                      decoder="capstone "+pack.capstone.__version__, predicates=pred,
                      raw_bytes=len(raw), records=len(raw)//24, payload_bytes=len(payload),
                      events_sha256=a.sha(raw), ops=[ops[pc] for pc in sorted(wanted[ix])],
                      complete=True, drops=0, returns=1, reason="callbacks",
                      observed_slots=rows[ix]["instructions"], signature=rows[ix])
        data = json.dumps(header,separators=(",",":"),sort_keys=True).encode()
        remaining -= 44 + len(data) + len(payload)
        check(remaining >= 0 and len(data) <= 16*MIB, "Selected traces exceed the storage budget.")
        target = folder/f"{ix}.dtrace"
        with target.open("xb") as output:
            digest = hashlib.sha256()
            for part in (pack.MAGIC, struct.pack("<I",len(data)),data,payload):
                digest.update(part)
                output.write(part)
            output.write(digest.digest())
        traces[ix] = target
    return traces


def profile(elf, work, req, opts, desktop, select, notify):
    check(type(req["observe"]) is int and 1<=req["observe"]<=30000
          and type(req["samples"]) is int and 1<=req["samples"]<=64, "Invalid observation request.")
    root = work.resolve()/"survey30"
    root.mkdir()
    image = elf.read_bytes()
    staged = root/"input.elf"
    staged.write_bytes(image)
    identity = a.inspect(image)
    symbols = a.memory.analyze(staged)
    funcs = a.cpu.functions(symbols)
    cb = a.cpu.callback_address(funcs, req.get("callback"))
    if req.get("callback") is not None or desktop.get("lab"):
        check(cb, "The requested callback could not be identified.")
    executable = thumb.executable_segments(image)
    if cb:
        check(any(va<=cb<va+len(blob) for va,blob in executable),
              "The requested callback is outside executable memory.")
    sample = desktop.get("pcm")
    synthetic = sample is None
    limitations = []
    if sample is None:
        sample = b"".join(struct.pack("<hh",i*179%18001-9000,4000-i*73%8001) for i in range(4800))
    duration = 0
    lab = bool(desktop.get("lab"))
    if not lab:
        legacy = desktop.get("legacy") or {}
        state = legacy.get("end", {})
        rate = state.get("slot_hz",0)
        words = state.get("dma",[{},{}])[1].get("length",0)
        period = words/(rate*2) if rate and words else .001
        ms = req.get("duration_ms") or min(60000, (req["observe"]+2)*period*1000
                                           + (200 if req.get("startup") else 0))
        check(0 < ms <= 60000, "Invalid observation duration.")
        if desktop.get("controls30"):
            initial, commands, _ = desktop["controls30"](req,ms)
            desktop = dict(desktop,initial=initial,commands=commands)
        else:
            duration = max(0,ms-opts.get("ms",0))/1000
        required = 4 * (1+int(max(rate//2+1, 48016)*ms/1000))
        check(0<len(sample)<=64*MIB and len(sample)%4==0 and required<=64*MIB,
              "Invalid offline stimulus size.")
        if len(sample)<required and synthetic:
            sample *= (required+len(sample)-1)//len(sample)
            limitations.append("The fixed stereo test clip repeats during observation.")
        elif len(sample)<required and any(sample):
            limitations.append("The input clip plays once. The offline codec supplies silence afterward.")
    notify("observe",f'Observing up to {req["observe"]} complete callbacks.')
    rows, info, survey = run_pass(root,image,desktop,opts,req,cb,sample,[],b"",duration)
    if not cb:
        check(len(rows)>=3 and info["dispatch"] and any(va<=info["callback"]<va+len(blob)
              for va,blob in executable), "No repeated indirect DMA callback. Supply its address.")
        limitations.append(f'Callback at {info["callback"]:#x} inferred from repeated indirect DMA dispatch and stereo arguments.')
    if len(rows)<req["observe"]:
        limitations.append(f'Observation ended after {len(rows)} of {req["observe"]} requested callbacks.')
    if survey["partial"]:
        limitations.append("An unfinished final callback was excluded.")
    if not lab:
        check_audio(rows, info["end"], state)
    selected = list(select(rows))
    check(0<len(selected)<=req["samples"] and all(type(i) is int and 0<=i<len(rows) for i in selected)
          and len(set(selected))==len(selected), "Invalid representative selection.")
    selected.sort()
    sites = (root/"survey"/"observed").read_bytes()
    notify("capture",f"Replaying the same inputs to record {len(selected)} representative callbacks.")
    other, meta, replay = run_pass(root,image,desktop,opts,req,cb,sample,selected,sites,duration)
    compare(rows, other)
    if not lab:
        check_audio(other, meta["end"], state)
    check((info["callback"],info["dispatch"])==(meta["callback"],meta["dispatch"]),
          "Callback dispatch changed during replay.")
    check(info["pcm_sha256"]==meta["pcm_sha256"],"Replay diverged in the offline output.")
    check(staged.read_bytes()==image==elf.read_bytes(), "Firmware changed during observation.")
    notify("decode","Verifying selected ARM instruction bytes and building the shared dictionary.")
    start = time.perf_counter()
    budget = opts.get("budget",64)*MIB
    meta.update(board=req.get("board","seed3"),firmware=identity,handoff=bool(a.handoff(image)),
                limits=dict(max_bytes=budget),symbols=[
                    {k:s[k] for k in ("name","address","size","kind")} for s in funcs.values() if s["size"]])
    traces = package(root, rows, selected, meta, budget)
    metrics = dict(survey=survey, replay=replay, pack_s=time.perf_counter()-start,
                   trace_bytes=sum(p.stat().st_size for p in traces.values()))
    return dict(rows=rows,traces=traces,limitations=limitations,metrics=metrics)
