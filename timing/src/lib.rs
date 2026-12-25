//! Standalone fixed-path analysis. There is no interface to advance a CPU.
#![recursion_limit = "512"]
pub mod architecture;
pub mod bus;
pub mod cache;
mod evidence;
pub mod integrity;
pub mod memory;
pub mod mpu;
pub mod pipeline;
pub mod predicate;
pub mod recommendations;
pub mod sensitivity;
pub mod trace;
use architecture::*;
use memory::*;
use pipeline::Score;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use trace::{num, Event, Trace};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub fn ensure(ok: bool, msg: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(msg.into())
    }
}
type Counts = BTreeMap<String, u64>;
fn add(map: &mut Counts, k: &str, n: u64) {
    if let Some(x) = map.get_mut(k) {
        *x += n;
    } else {
        map.insert(k.to_owned(), n);
    }
}
fn top(x: &Counts) -> Vec<Value> {
    let mut v = x.iter().map(|(k, n)| (*n, k)).collect::<Vec<_>>();
    v.sort_unstable_by(|a, b| b.cmp(a));
    v.truncate(24);
    v.into_iter()
        .map(|(count, name)| json!({"name":name,"count":count}))
        .collect()
}
pub fn distribution(v: &[u64]) -> Value {
    if v.is_empty() {
        return Value::Null;
    }
    let mut s = v.to_vec();
    s.sort_unstable();
    let mean = s.iter().map(|&x| x as u128).sum::<u128>() as f64 / s.len() as f64;
    json!({"n":s.len(),"min":s[0],"mean":mean,
 "max":s.last(),"median":(s[(s.len()-1)/2] as f64+s[s.len()/2] as f64)/2.0,"p95":s[(s.len()*95).div_ceil(100)-1],"p99":s[(s.len()*99).div_ceil(100)-1],"sd_population":(s.iter().map(|&x|(x as f64-mean).powi(2)).sum::<f64>()/s.len() as f64).sqrt()})
}
type Symbols = BTreeMap<u32, (u32, String)>;
fn lookup(m: &Symbols, a: u32) -> Option<&str> {
    m.range(..=a)
        .next_back()
        .filter(|(&b, (s, _))| a - b < *s)
        .map(|(_, (_, s))| s.as_str())
}
fn overlap(a: u32, n: u32, b: u32, m: u32) -> bool {
    a < b.saturating_add(m) && b < a.saturating_add(n)
}
fn mapping(p: &Profile, tr: &Trace) -> Result<Option<(u32, u32, u32)>> {
    let Some(change) = &p.relocate else {
        return Ok(None);
    };
    let matches = tr
        .symbols
        .iter()
        .filter(|s| s.name == change.symbol)
        .collect::<Vec<_>>();
    ensure(
        matches.len() == 1,
        "unique sized relocation symbol required",
    )?;
    let s = matches[0];
    let end = change.to.checked_add(s.size).ok_or("address overflow")?;
    ensure(
        s.size > 0 && change.to % 4 == 0 && region(change.to) == region(end - 1),
        "alignment or capacity",
    )?;
    let code = s.kind == "function";
    ensure(
        if code {
            region(change.to) == "ITCM"
        } else {
            matches!(
                region(change.to),
                "DTCM" | "AXI" | "SRAM1" | "SRAM2" | "SRAM3"
            )
        },
        "invalid hypothetical destination",
    )?;
    for seg in tr.head["firmware"]["segments"]
        .as_array()
        .ok_or("missing segments")?
    {
        let a = u32::from_str_radix(
            seg["vma"]
                .as_str()
                .ok_or("bad segment")?
                .trim_start_matches("0x"),
            16,
        )?;
        ensure(
            !overlap(change.to, s.size, a, num(seg, "memory_bytes")? as u32),
            "destination overlaps ELF reservation",
        )?;
    }
    for i in 0..8 {
        let base = reg(&tr.head, 0x4002001c + i * 24) as u32;
        let n = num(&tr.head["start"]["dma"][i as usize], "length")? as u32;
        if n > 0 {
            ensure(
                !overlap(s.address, s.size, base, n.saturating_mul(4))
                    && !overlap(change.to, s.size, base, n.saturating_mul(4)),
                "DMA-owned range cannot be reclassified",
            )?
        }
    }
    Ok(Some((s.address, s.size, change.to)))
}
pub fn analyze(path: &Path, elf: Option<&Path>, p: &Profile, level: u8) -> Result<Value> {
    analyze_focus(path, elf, p, level, None)
}
pub fn analyze_focus(
    path: &Path,
    elf: Option<&Path>,
    p: &Profile,
    level: u8,
    focus: Option<usize>,
) -> Result<Value> {
    ensure(level <= 3, "Level 4 requires physical calibration")?;
    let mut tr = Trace::open(path, elf)?;
    let change = mapping(p, &tr)?;
    let remap = |a: u32| {
        if let Some((start, n, to)) = change {
            if a >= start && a - start < n {
                return to + (a - start);
            }
        }
        a
    };
    let h = tr.head.clone();
    let cfg = config(&h, p)?;
    let detailed = matches!(h["mode"].as_str(), Some("full" | "cache" | "memory"));
    let dynamic = detailed || h["mode"] == "branch";
    let signals = h["mode"] == "full" || h["mode"] == "interrupt";
    let filtered = h["limits"]["region"] != json!([0, 4294967296u64]);
    ensure(
        change.is_none() || (detailed && !filtered && signals),
        "relocation requires a full trace",
    )?;
    let active = if !dynamic || filtered {
        0
    } else if !detailed {
        level.min(2)
    } else {
        level
    };
    let mut memory = Memory::new(p, &h, &cfg);
    let (mut funcs, mut objects) = (Symbols::new(), Symbols::new());
    for s in &tr.symbols {
        let map = if s.kind == "function" {
            &mut funcs
        } else {
            &mut objects
        };
        map.insert(s.address, (s.size, s.name.clone()));
    }
    let mut pipe = Score::default();
    let mut mem = Score::default();
    let mut kinds = Counts::new();
    let mut calls = Counts::new();
    let mut ops = Counts::new();
    let mut unsupported = Counts::new();
    let mut functions = Counts::new();
    let mut owners = Counts::new();
    let mut pages = Counts::new();
    let mut by_object = Counts::new();
    let mut traffic: BTreeMap<String, Traffic> = BTreeMap::new();
    let mut blocks = 0u64;
    let mut selected = 0u64;
    let mut predicated = 0;
    let mut conditions = predicate::Predicates::new(&h)?;
    let mut last_pc = 0u32;
    let mut second = 0;
    let mut unbound = 0;
    let mut pending = Vec::new();
    let mut dma = [0u64; 8];
    let mut requests = [0u64; 2];
    let mut irq = Vec::<u32>::new();
    let mut timeline = Vec::new();
    let mut changes = Vec::new();
    let mut callbacks = Vec::new();
    let mut phases = Counts::new();
    let mut vectors = Counts::new();
    let mut starts = None;
    let mut entries = 0;
    let mut partial = 0;
    let mut max_depth = 0;
    let tx = reg(&h, 0x4002001c) as u32;
    let mut miss_pc = BTreeMap::<u32, u64>::new();
    let mut dmiss = Counts::new();
    let mut phase_detail = Counts::new();
    let mut call_ix = 0usize;
    let mut cache_start = (0, 0);
    let mut cache_samples = vec![];
    let mut service = vec![];
    let mut irq_request = [None; 8];
    let mut last_edge = [None; 8];
    let mut dma_examples = vec![];
    let mut irq_ticks = vec![];
    let mut tx_writes = 0u64;
    let mut totals: std::collections::HashMap<u32, integrity::Activity> = tr
        .ops
        .keys()
        .map(|&pc| (pc, integrity::Activity::default()))
        .collect();
    let mut dma_hash = integrity::TransferDigest::default();
    let mut validation = integrity::Validation::default();
    let mut callback_device = (0, 0);
    let mut fetch_traffic = BTreeMap::<&'static str, Traffic>::new();
    let mut region_traffic = BTreeMap::<&'static str, Traffic>::new();
    let mut by_page = BTreeMap::<u32, u64>::new();
    let mut bootstrap = crate::mpu::Mpu::default();
    if let Some(words) = h["boot_mpu"].as_array() {
        for e in words {
            let a = e[0].as_u64().ok_or("bad MPU write")? as u32;
            ensure((0xe000ed94..=0xe000edb8).contains(&a), "bad MPU address")?;
            bootstrap.write(a, e[1].as_u64().ok_or("bad MPU value")? as u32);
        }
        ensure(bootstrap.invalid == 0, "invalid MPU region index")?;
        if p.mpu != "background" {
            memory.mpu = bootstrap.clone();
        }
    }
    let mut previous: Option<(u32, &str)> = None;
    let mut taken = 0;
    let mut sequential = 0;
    let mut stop = false;
    let mut end = false;
    let mut records = 0;
    let mut verified = BTreeSet::new();
    let mut stream_gaps = 0;
    let mut dma_unknown = 0;
    let mut irq_unpaired = 0;
    let mut branches_unresolved = 0;
    let mut start_ok = false;
    let mut end_ok = false;
    let mut cut = None;
    let mut read_paths = 0;
    let mut writes = 0;
    let mut config_changed = cfg["stable_endpoints"] != true;
    let mut latest = 0;
    let mut return_address = None;

    let mut ambiguous = 0;
    let mut argument_errors = 0;
    let mut self_write = false;
    let mut pending_frames = Vec::new();
    let mut durations: BTreeMap<u32, Vec<u64>> = BTreeMap::new();
    let mut edge_counts = [[0u64; 2]; 8];
    let mut phase_costs = Counts::new();
    let mut unexpected = 0;
    let mut contexts = Counts::new();
    tr.stream(|ev,dict|{
        let Event(tag, a, b, c, d) = ev;
        records += 1;
        ensure(
            !end && (!stop || matches!(tag, 31 | 50..=53 | 60 | 61)),
            "invalid record order",
        )?;
        if matches!(tag, 5..=11 | 31) {
            ensure(
                d >= latest && d <= num(&h["end"], "virtual_ns")?,
                "nonmonotonic event time",
            )?;
            latest = d;
            if timeline.len() < 4096 && tag != 10 && tag != 11 {
                timeline.push(json!({"event":match tag{5=>"irq+",6=>"irq-",7=>"callback+",8=>"callback-",9=>"dma_irq",_=>"stop"},
     "ns":d,"slot":dynamic.then_some(blocks),"a":a,"b":b,"c":c}));
            }
        }
        match tag {
            40 | 50 => {
                let s = &h[if tag == 40 { "start" } else { "end" }];
                ensure(
                    s["counter"] == d && s["pc"] == a && s["sp"] == b && s["slot_hz"] == c,
                    "state mismatch",
                )?;
                if tag == 40 {
                    ensure(records == 1, "start not first")?;
                    start_ok = true
                } else {
                    end_ok = true
                }
            }
            41 | 51 => {
                let s = &h[if tag == 41 { "start" } else { "end" }];
                ensure(
                    s["virtual_ns"] == d && s["slots"] == c && s["under"] == a && s["over"] == b,
                    "clock mismatch",
                )?;
            }
            42 | 52 => {
                let s = &h[if tag == 42 { "start" } else { "end" }]["dma"][a as usize];
                ensure(
                    s["words"] == b && s["length"] == c && s["errors"] == d,
                    "DMA state mismatch",
                )?;
            }
            43 | 53 => ensure(
                h[if tag == 43 { "start" } else { "end" }]["registers"][format!("{a:#x}")] == b,
                "register mismatch",
            )?,
            61 => ensure(h["all_slots"] == d, "full span counter")?,
            60 => {
                ensure(
                    stop && end_ok && h["records"] == records,
                    "invalid termination",
                )?;
                end = true;
            }
            30 => {
                ensure(
                    ["duration", "instructions", "callbacks", "storage"]
                        .get(a as usize)
                        .copied()
                        == h["reason"].as_str()
                        && (a != 0 || h["observed_slots"] == h["all_slots"]),
                    "stop reason or duration mismatch",
                )?;
                ensure(
                    c == 0
                        && h["observed_slots"] == d
                        && h["returns"] == b
                        && (!dynamic || blocks == d),
                    "slot count mismatch",
                )?;
                stop = true;
            }
            31 => cut = Some(d),
            12 => {
                let op = dict.get(&a).ok_or("opcode missing")?;
                ensure(op.size == b && op.code == c, "encoding mismatch")?;
                verified.insert(a);
            }
            20..=23 => {
                ensure(
                    detailed
                        && matches!(c, 1 | 2 | 4 | 8)
                        && b.checked_add(c - 1).is_some()
                        && pending.len() < 8192,
                    "invalid data access",
                )?;
                pending.push(ev)
            }
            2 => {
                ensure(filtered && pending.is_empty(), "unexpected filter gap")?;
                blocks += b as u64;
                previous = None;
                conditions.gap();
            }
            1 => {
                ensure(dynamic && (1..=65536).contains(&b), "bad block length")?;
                blocks += b as u64;
                selected += b as u64;
                let mut pc = a;
                let mut ix = 0;
                let cur = *irq.last().unwrap_or(&0);
                let phase = if cur != 0 && cur != 28 && cur != 27 {
                    "other_irq"
                } else if starts.is_some() {
                    "callback"
                } else if cur != 0 {
                    "audio_wrapper_irq"
                } else {
                    "foreground"
                };
                add(&mut phases, phase, b as u64);
                let phase_start = mem.cycles;
                let selected_callback=starts.is_some() && focus==Some(call_ix);
                pipe.timeline_limit=focus.map(|_|if selected_callback{256}else{0});
                mem.timeline_limit=pipe.timeline_limit;
                for _ in 0..b {
                    let op = dict.get(&pc).ok_or("missing executed prefix opcode")?;
                    ensure(verified.contains(&pc), "forward opcode reference")?;
                    let counter=totals.get_mut(&pc).unwrap();
                    counter.slots+=1;
                    counter.focus_slots+=u64::from(selected_callback);
                    counter.callback_slots+=u64::from(phase=="callback");
                    let tick_start=if active>=3{mem.cycles}else{pipe.cycles};
                    let prev_d=memory.d.stats.misses;
                    let func=lookup(&funcs,pc).unwrap_or("anonymous");
                    if phase=="audio_wrapper_irq"{
                      let stage=if func.contains("HAL_"){"HAL"}else if func.contains("IRQHandler"){"vector"}else if func.contains("daisy"){"library"}else{"other"};
                      add(&mut phase_detail,stage,1);
                    }
                    if op.kind == "unknown" {
                        add(&mut unsupported, &op.op, 1);
                    }
                    let unresolved=conditions.unresolved;
                    let (guarded,failed)=conditions.advance(op)?;
                    let effect=if !guarded{integrity::Effect::Unconditional}else if failed{integrity::Effect::Failed}
                        else if conditions.unresolved>unresolved{integrity::Effect::Unresolved}else{integrity::Effect::Passed};
                    predicated+=i32::from(guarded);
                    if let Some((fall, kind)) = previous.take() {
                        if matches!(kind, "branch" | "return" | "call") {
                            if kind == "call" {
                                counter.calls+=1;
                                add(&mut calls, &func, 1)
                            }
                            pipe.branch(last_pc,pc!=fall,p);mem.branch(last_pc,pc!=fall,p);
                            if pc != fall {
                                taken += 1;
                            } else {
                                sequential += 1
                            }
                        } else if pc != fall {
                            unexpected += 1
                        }
                    }
                    let vpc = remap(pc);
                    let im=memory.i.stats.misses; let fetch = if active >= 3 {
                        memory.access(vpc, op.size, false, true, mem.cycles)
                    } else {
                        0
                    };
                    if memory.i.stats.misses>im{*miss_pc.entry(pc).or_default()+=memory.i.stats.misses-im;}
                    fetch_traffic
                        .entry(region(vpc))
                        .or_default()
                        .see(vpc, op.size, false);
                    let mut data = 0;
                    let before_ix = ix;
                    while let Some(&Event(t, ip, physical, width, value)) = pending.get(ix) {
                        if ip != pc && !(op.size == 4 && ip == pc + 2) {
                            break;
                        }
                        if ip != pc {
                            second += 1
                        }
                        if !matches!(
                            op.kind.as_str(),
                            "load" | "store" | "stack" | "multiple" | "return" | "exclusive" | "branch"
                        ) {
                            ambiguous += 1
                        }
                        if let Some((orig, len, to)) = change {
                            ensure(
                                !overlap(physical, width, to, len),
                                "destination used by observed data",
                            )?;
                            ensure(
                                !overlap(physical, width, orig, len)
                                    || (physical >= orig && physical - orig + width <= len),
                                "split relocation",
                            )?;
                        }
                        let addr = remap(physical);
                        let w = t % 2 == 1;
                        let r = region(addr);
                        region_traffic
                            .entry(r)
                            .or_default()
                            .see(addr, width, w);
                        counter.bytes+=width as u64;
                        add(&mut contexts, phase, width as u64);
                        add(&mut owners, &func, width as u64);
                        *by_page.entry(addr&!4095).or_default()+=width as u64;
                        let object = lookup(&objects, physical)
                            .map(str::to_owned)
                            .unwrap_or_else(|| format!("anonymous {:#x}", physical & !4095));
                        add(&mut by_object, &format!("{r}/{object}"), width as u64);
                        if matches!(r, "MMIO" | "PPB") {
                            read_paths += 1
                        }
                        if active>=3 {
                          let before=memory.d.stats.misses;
                          data+=memory.access(addr,width,w,false,mem.cycles+fetch+data);
                          if before!=memory.d.stats.misses{add(&mut dmiss,&object,memory.d.stats.misses-before);}
                        }
                        if w && tx!=0 && physical>=tx && ((physical-tx) as u64)<h["start"]["dma"][0]["length"].as_u64().unwrap_or(0)*4 {tx_writes+=1;}

                        if w {
                            if dict
                                .range(physical.saturating_sub(3)..=physical + width - 1)
                                .any(|(&pc, ins)| overlap(physical, width, pc, ins.size))
                            {
                                self_write = true;
                            }
                            writes += 1;
                            if matches!(physical,0x58024400..=0x58024454|0x52004140..=0x52004154|0x40015804|0xe000ed14|0xe000ed94..=0xe000edb8|0x52002000|0x52005000|0x40020010|0x40020028|0x40020800|0x40020804)
                            {
                                config_changed = true;
                                if changes.len() < 256 {
                                    changes.push(json!({"pc":pc,"address":physical,"value":value,"block_end_slot":blocks}))
                                }
                            }
                            if active >= 3 {
                                data += memory.maintenance(physical, value as u32, mem.cycles)
                            }
                        }
                        ix += 1;
                    }
                    if detailed {validation.check(op,effect,&pending[before_ix..ix])?;}
                    ensure(!failed || before_ix==ix,"predicate-failed memory effect")?;
                    if active>=2 {if failed{pipe.suppressed(op,p,0)}else{pipe.issue_slot(op,p,0,0,ix-before_ix,guarded)}}
                    if active>=3 {if failed{mem.suppressed(op,p,fetch)}else{mem.issue_slot(op,p,fetch,data,ix-before_ix,guarded)}}
                    counter.i+=memory.i.stats.misses-im;
                    counter.d+=memory.d.stats.misses-prev_d;
                    counter.ticks+=(if active>=3{mem.cycles}else{pipe.cycles})-tick_start;
                    last_pc=pc;
                    let branch=match op.kind.as_str(){"return"=>"return","branch"=>"branch","call"=>"call",_=>"ordinary"};

                    pc = pc.checked_add(op.size).ok_or("PC wrap")?;
                    previous = Some((pc, if failed{"ordinary"}else{branch}));
                }
                add(&mut phase_costs, phase, mem.cycles - phase_start);
                unbound += pending.len() - ix;
                pending.clear();
            }
            5 | 6 => {
                if tag==5{validation.boundary(if (3..=6).contains(&a){"fault"}else{"interrupt"});}
                if previous
                    .take()
                    .is_some_and(|(_, k)| matches!(k, "branch" | "return" | "call"))
                {
                    branches_unresolved += 1
                }
                if tag==5{conditions.entry()}else{conditions.exit()}
                if tag == 5 {
                    irq_ticks.push((mem.cycles,d,tx_writes,callbacks.len()));pending_frames.push(blocks);
                    irq.push(a);
                    max_depth = max_depth.max(irq.len());
                    add(&mut vectors, &a.to_string(), 1)
                } else if let Some(vector) = irq.pop() {
                    let (cost,ns,tx0,cb0)=irq_ticks.pop().ok_or("unmatched service")?;
                    let stream=vector.checked_sub(27).filter(|v|*v<8).map(|v|v as usize);
                    let req=stream.and_then(|i|irq_request[i].take()).filter(|t|*t<=ns);
                    let edge=stream.and_then(|i|last_edge[i].take()).filter(|t|*t<=ns);
                    if service.len()<2048{service.push(json!({"vector":vector,"irq_ns":req,"boundary_ns":edge,"nominal_next_ns":edge.zip(cfg["period_us"].as_f64()).map(|(e,period)|e as f64+period*1000.),"ticks_per_budget":cfg["cycle_budget"].as_f64().filter(|_|active>=3).map(|b|(mem.cycles-cost)as f64/b),"entry_ns":ns,"exit_ns":d,"ticks":(active>=3).then_some(mem.cycles-cost),"tx_stores":detailed.then_some(tx_writes-tx0),"returns":callbacks.len()-cb0}));}
                    durations
                        .entry(vector)
                        .or_default()
                        .push(blocks - pending_frames.pop().ok_or("IRQ mismatch")?)
                } else {
                    irq_unpaired += 1
                }
            }
            7 => {
                if starts.is_some() {
                    partial += 1
                }
                if let Some(frames) = cfg["frames"].as_u64() {
                    if c as u64 != frames && c as u64 != 2 * frames {
                        argument_errors += 1
                    }
                }
                memory.device.callback=true;
                callback_device=(memory.device.cpu_unknown,memory.device.dma_unknown);
                cache_start=(memory.i.stats.misses,memory.d.stats.misses);starts = Some((blocks, pipe.cycles, mem.cycles, d, c));
                entries += 1;
                return_address = Some(b);
            }
            8 => {
                ensure(
                    return_address.take() == Some(a),
                    "unexpected callback return",
                )?;
                let (start, prior, before, ns, size) = starts.take().ok_or("unmatched callback")?;
                let count = blocks - start;
                if active>=3 && call_ix<256{cache_samples.push(json!({"callback":call_ix,"i_misses":memory.i.stats.misses-cache_start.0,"d_misses":memory.d.stats.misses-cache_start.1}));}
                call_ix+=1;
                let cycles = if active >= 3 {
                    Some(mem.cycles - before)
                } else if active >= 2 {
                    Some(pipe.cycles - prior)
                } else {
                    None
                };
                memory.device.callback=false;
                callbacks.push(json!({"unknown_cpu_services":(active>=3).then_some(memory.device.cpu_unknown-callback_device.0),
                    "unknown_dma_services":(active>=3 && signals).then_some(memory.device.dma_unknown-callback_device.1),"start_ns":ns,"end_ns":d,"argument":size,"start_slot":dynamic.then_some(start),"end_slot":dynamic.then_some(blocks),
     "slots":dynamic.then_some(count),"pipeline":(active>=2).then_some(pipe.cycles-prior),
     "modeled":cycles,"conditional_utilization":cfg["cycle_budget"].as_f64().zip(cycles).map(|(budget,c)|c as f64/budget)}));
            }
            9 => {ensure(a < 8 && b <= 1, "invalid IRQ line")?;if b==1{irq_request[a as usize]=Some(d);}},
            10 => {
                ensure(a < 8 && signals, "unexpected DMA event")?;
                let i = a as usize;
                dma[i] += 1;
                let origin = &h["start"]["dma"][i];
                if num(origin, "words")? + dma[i] != b as u64 {
                    stream_gaps += 1
                }
                let len = num(origin, "length")? as u32;
                let base = 0x40020010 + a * 24;
                let cr = reg(&h, base) as u32;
                let w = 1 << ((cr >> 13) & 3);
                if len>0 && (c==0 || c==len || c==len/2) {last_edge[i]=Some(d);}
                if len > 0 && c == len / 2 {
                    edge_counts[i][0] += 1
                }
                if c == len || c == 0 {
                    edge_counts[i][1] += 1
                }
                if w > 4
                    || cr & 1 == 0
                    || (cr >> 11) & 3 != (cr >> 13) & 3
                    || (cr >> 6) & 3 > 1
                    || cr & (0x1e480a0 | (1 << 9)) != 0
                    || len == 0
                    || c > len
                    || config_changed
                {
                    dma_unknown += 1
                } else {
                    ensure(len<=65535,"DMA length exceeds NDTR field")?;
                    let index = (len - c % len - 1) % len;
                    let addr = (reg(&h, base + 12) as u32)
                        .checked_add(if cr & 1024 != 0 {
                            index.checked_mul(w).ok_or("DMA overflow")?
                        } else {
                            0
                        })
                        .ok_or("DMA wrap")?;
                    let write = cr & 64 == 0;
                    if dma_examples.len()<32{dma_examples.push(json!({"stream":i,"ns":d,"memory":addr,"peripheral":reg(&h,base+8),"width":w,"write_to_ram":write,"ndtr":c,"circular":cr&256!=0,"fifo":"unobserved","priority":(cr>>16)&3,"mburst":cr>>23&3,"pburst":cr>>21&3}));}
                    traffic
                        .entry(format!("DMA1/{}", region(addr)))
                        .or_default()
                        .see(addr, w, write);
                    let par = reg(&h, base + 8) as u32;
                    dma_hash.record(a,reg(&h,base+4) as u32,len,c,cr,addr,par,w)?;
                    traffic
                        .entry(format!("DMA1/{}", region(par)))
                        .or_default()
                        .see(par, w, !write);
                    if active >= 3 {
                        if memory.d.contains(addr) {
                            memory.coherence += 1
                        }
                        memory.bus("DMA1", addr, w, write, mem.cycles);
                        memory.bus("DMA1", par, w, !write, mem.cycles);
                    }
                }
            }
            11 => {
                ensure(a < 2 && signals, "SAI line")?;
                requests[a as usize] += 1;
            }
            _ => return Err(format!("unrecognized record {tag}").into()),
        }
        Ok(())
    })?;
    ensure(
        start_ok && end && cut.is_some() && pending.is_empty() && verified.len() == tr.ops.len(),
        "missing records",
    )?;
    ensure(!self_write, "observed write to executed code")?;
    ensure(
        unbound == 0,
        "memory PC outside executed block or out of order",
    )?;
    if signals && h["reason"] == "duration" {
        for (i, n) in dma.iter().enumerate() {
            let before = num(&h["start"]["dma"][i], "words")?;
            let after = num(&h["end"]["dma"][i], "words")?;
            if after != before + n {
                stream_gaps += 1
            }
        }
    }
    if stream_gaps != 0 && signals {
        return Err("DMA count does not reconcile".into());
    }
    for (r, t) in fetch_traffic {
        traffic.insert(format!("fetch/{r}"), t);
    }
    for (r, t) in region_traffic {
        traffic.insert(format!("CPU/{r}"), t);
    }
    for (addr, n) in by_page {
        pages.insert(format!("{addr:#010x}"), n);
    }
    let mut imiss = Counts::new();
    let mut attributes: BTreeMap<(u32, Option<u32>), integrity::Activity> = BTreeMap::new();
    for (pc, entry) in totals {
        let n = entry.slots;
        if n == 0 {
            continue;
        };
        let op = &tr.ops[&pc];
        let f = lookup(&funcs, pc)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("page {:#x}", pc & !4095));
        let key = funcs
            .range(..=pc)
            .next_back()
            .filter(|(&a, (size, _))| pc - a < *size)
            .map(|(&a, (size, _))| (a, Some(*size)))
            .unwrap_or((pc & !4095, None));
        attributes.entry(key).or_default().append(&entry);
        add(&mut functions, &f, n);
        add(&mut kinds, &op.kind, n);
        add(&mut ops, &op.op, n);
        if let Some(m) = miss_pc.get(&pc) {
            add(&mut imiss, &f, *m)
        }
    }
    let slots = num(&h, "observed_slots")?;
    let budget = cfg["cycle_budget"]
        .as_f64()
        .filter(|_| !config_changed && argument_errors == 0);
    conditions.finish()?;
    ensure(
        focus.is_none_or(|i| i < call_ix),
        "callback index outside complete spans",
    )?;
    let invalid_path =
        ambiguous > 0 || unexpected > 0 || !unsupported.is_empty() || pipe.unknown > 0;
    validation.boundary("capture");
    let missing = validation.missing;
    let invalid_service = active >= 3 && (validation.invalid() || dma_unknown > 0);
    let valid_timing = active >= 2 && !config_changed && !invalid_path && !invalid_service;
    let mut ranked = attributes.into_iter().collect::<Vec<_>>();
    ranked.sort_by_key(|(_, f)| std::cmp::Reverse((f.focus_slots, f.slots)));
    let function_count = ranked.len();
    let detail=ranked.into_iter().take(256).map(|((pc,size),f)|{
        let name=if size.is_some(){funcs[&pc].1.clone()}else{format!("page {pc:#x}")};
        json!({"name":name,"pc":pc,"size":size,"slots":f.slots,"calls":f.calls,
            "focus_slots":focus.map(|_|f.focus_slots),"callback_slots":(entries>0).then_some(f.callback_slots),"bytes":detailed.then_some(f.bytes),
            "modeled_ticks":valid_timing.then_some(f.ticks),"i_misses":(active>=3).then_some(f.i),"d_misses":(active>=3).then_some(f.d)})
    }).collect::<Vec<_>>();
    if config_changed || argument_errors > 0 || invalid_path || invalid_service {
        for row in &mut callbacks {
            row["conditional_utilization"] = Value::Null;
            if config_changed || invalid_path {
                row["pipeline"] = Value::Null;
            }
            if config_changed || invalid_path || invalid_service {
                row["modeled"] = Value::Null;
            }
        }
    }
    let duration = cut.unwrap().saturating_sub(num(&h["start"], "virtual_ns")?);
    let rate_summary: BTreeMap<_, _> = vectors
        .iter()
        .map(|(k, v)| {
            (
                k,
                if duration > 0 {
                    Some(*v as f64 * 1e9 / duration as f64)
                } else {
                    None
                },
            )
        })
        .collect();
    let traffic_rates: BTreeMap<_, _> = memory
        .paths
        .iter()
        .map(|(k, v)| {
            (
                k,
                if duration > 0 {
                    Some(v.bytes as f64 * 1e9 / duration as f64)
                } else {
                    None
                },
            )
        })
        .collect();
    let mut priorities = BTreeMap::new();
    for k in vectors.keys() {
        let id = k.parse::<u32>()?;
        if (24..32).contains(&id) {
            let n = id - 16;
            priorities.insert(k, (reg(&h, 0xe000e400 + (n & !3)) >> (8 * (n % 4))) & 255);
        }
    }
    let samples = callbacks
        .iter()
        .filter_map(|x| x["modeled"].as_u64())
        .collect::<Vec<_>>();
    let stats = distribution(&samples);
    let avg = stats["mean"].as_f64().zip(budget).map(|(t, b)| t / b);
    let worst = stats["max"].as_f64().zip(budget);
    let risks = read_paths > 0 || !vectors.is_empty() || config_changed;
    let mut warnings=vec!["Uncalibrated fixed-path scenario. No WCET or hardware safety inference.","Interrupt timestamps use virtual synchronization points. Exception stacking and speculative work are not observed."];
    if memory.unsupported > 0 {
        warnings.push("Unknown device response durations. Conditional totals include only supported transfer demand and exclude unresolved waits, contention and deadline effects.");
    }
    if validation.invalid() && missing == 0 {
        warnings.push("Incomplete data transfers at fault, interrupt or capture boundary. Memory-aware totals withheld.");
    }
    if validation.exclusive_no_store > 0 {
        warnings.push("STREX without an observed write. Reservation status was not captured.");
    }
    if conditions.unresolved > 0 {
        warnings.push(
            "Missing predicate outcomes. Unresolved slots assumed active in sensitivity model.",
        )
    }
    if !signals {
        warnings.push("DMAMUX and SAI traffic unavailable. DMA service excluded.");
    }
    if !detailed {
        warnings
            .push("CPU data addresses unavailable. Configuration stability uses endpoints only.");
    }
    if !dynamic {
        warnings.push("No dynamic PC stream. No per-event slot attribution.");
    }
    if !unsupported.is_empty() {
        warnings.push("Missing cost excludes timing totals.");
    }
    if risks {
        warnings.push("Potential timing-dependent divergence. Interrupt order, polling or data visibility could change.")
    }
    if !unsupported.is_empty() {
        warnings.push("Unknown operations have no assigned cost.")
    }
    if missing > 0 {
        warnings.push("Missing expected memory operation. Memory estimate withheld.")
    }
    if argument_errors > 0 {
        warnings.push("Callback argument conflicts with DMA length.")
    }
    if !detailed {
        warnings.push("No CPU data-access trace.")
    }
    if filtered {
        warnings.push("Block-start filter excludes context. Timing disabled.")
    }
    if config_changed {
        warnings.push("Configuration changed. Constant-configuration timing withheld.")
    }
    if !cfg["core_verified"].as_bool().unwrap_or(false) {
        warnings.push("Unverified core clock or modeled bootloader handoff.")
    }
    if dma_unknown > 0 {
        warnings.push("DMA routing or state ambiguous. Some transfer addresses omitted.")
    }
    if ambiguous > 0 || unexpected > 0 {
        warnings.push("Unresolved PC transitions or memory opcode associations.")
    }
    if config_changed || invalid_path || invalid_service {
        for s in &mut service {
            s["ticks"] = Value::Null;
            s["ticks_per_budget"] = Value::Null;
        }
    }
    let dma_counts = signals.then_some(dma);
    let mut report = json!({"schema":2,
 "device_service":(active>=3).then_some(&memory.device),
 "callback_focus":focus,"function_detail":dynamic.then_some(detail),"function_count":dynamic.then_some(function_count),
 "memory_validation":detailed.then_some(&validation),"service":service,"wrapper_detail":phase_detail,
 "cache_detail":(active>=3).then(||json!({"misses_by_function":top(&imiss),"misses_by_object":top(&dmiss),"per_callback":cache_samples,"i_evictions":memory.i.evictions,"d_evictions":memory.d.evictions,"d_writebacks":memory.d.writebacks,"i_accesses":memory.i.accesses,"i_misses":memory.i.misses,"d_accesses":memory.d.accesses,"d_misses":memory.d.misses,"i_occupancy":memory.i.occupancy(),"d_occupancy":memory.d.occupancy(),"fetch_buffer_hits":memory.fetch_reuse})),
 "mpu":memory.mpu,"attribute_risks":memory.attribute_risks,"fabric":(active>=3).then_some(&memory.fabric),
 "predicates":dynamic.then_some(&conditions),"cost_gaps":pipe.unknown,
 "architectural_effect_slots":(dynamic && !filtered && conditions.unresolved==0).then_some(selected.saturating_sub(conditions.failed)),
 "partial_tail":starts.map(|(st,_,_,ns,_)|json!({"start_ns":ns,"start_slot":st,"slots":dynamic.then_some(blocks-st)})),"board":h["board"],"firmware":h["firmware"]["sha256"],"trace_bytes":tr.bytes,
 "trace":h,"configuration":cfg,"scenario":p,"level":active,"requested_level":level,"status":"uncalibrated",
 "coverage":{"slots":slots,"selected":dynamic.then_some(selected),"unique":dynamic.then_some(tr.ops.len()),"second_halfword":detailed.then_some(second),
 "missing_scalar_or_multi":detailed.then_some(missing),"ambiguous_memory":detailed.then_some(ambiguous),"unresolved_edges":unexpected,"predicated_slots":predicated,"unsupported":unsupported,
 "data":detailed,"signals":signals,"filtered":filtered,"configuration_changes":changes,"constant_configuration":!config_changed},
 "instruction_mix":kinds,"opcodes":top(&ops),"functions":top(&functions),"calls":top(&calls),
 "branches":{"redirects":taken,"fallthrough":sequential,"interrupted":branches_unresolved},
 "documented_mac_issue_floor":(active>=1).then_some(kinds.get("mac").copied().unwrap_or(0)),
 "issue_floor":(active>=1 && conditions.unresolved==0).then_some((slots-conditions.failed).div_ceil(2)),"slot_floor_scenario":(active>=1).then_some(slots.div_ceil(2)),
 "pipeline":(active>=2 && !config_changed && !invalid_path).then_some(&pipe),"with_memory":(active>=3 && !config_changed && !invalid_path && !invalid_service).then_some(&mem),
 "traffic":traffic,"pages":pages,"by_symbol":top(&by_object),"by_function_bytes":top(&owners),"context_bytes":contexts,
 "cache":(active>=3).then(||json!({"instruction":memory.i.stats,"data":memory.d.stats,"coherence_risk_events":memory.coherence,"unsupported_maintenance":memory.partial_maintenance})),
 "requested_bytes_per_virtual_s":traffic_rates,"external":(active>=3).then_some(memory.external),"paths":(active>=3).then_some(memory.paths),"unknown_device_services":(active>=3).then_some(memory.unsupported),
 "dma":{"digest":signals.then(||dma_hash.finish()),"inferred_examples":dma_examples,"half_full_derived":signals.then_some(edge_counts),"stream_events":dma_counts,"sai_assertions":signals.then_some(requests),"unknown_addresses":signals.then_some(dma_unknown),"gaps":signals.then_some(stream_gaps)},
 "interrupts":{"entries":vectors,"entry_hz":rate_summary,"sampled_priorities":priorities,"inclusive_handler_slots":dynamic.then_some(durations),"max_depth":max_depth,"unmatched":irq_unpaired+irq.len(),"duration_ns":duration,"timeline":timeline,"timeline_cap":4096},
 "phase_modeled_cost":(active>=3 && !config_changed && !invalid_path && !invalid_service).then_some(phase_costs),"phase_slots":phases,"callback":{"argument_conflicts":argument_errors,"entered":entries,"partial":partial+usize::from(starts.is_some()),"samples":callbacks,
 "conditional_cycles":stats,"mean_utilization":avg,"max_utilization":worst.map(|(t,b)|t/b),
 "possible_divergence":risks},"limitations":warnings,"cpu_writes":writes});
    if !dynamic {
        for k in ["predicated_slots", "unresolved_edges", "unsupported"] {
            report["coverage"][k] = Value::Null
        }
    }
    if !dynamic {
        for k in [
            "instruction_mix",
            "functions",
            "calls",
            "opcodes",
            "branches",
            "phase_slots",
        ] {
            report[k] = Value::Null
        }
    }
    if !detailed {
        for k in [
            "cpu_writes",
            "by_symbol",
            "by_function_bytes",
            "context_bytes",
            "pages",
        ] {
            report[k] = Value::Null
        }
    }
    if change.is_some() {
        ensure(
            dma_unknown == 0 && !config_changed,
            "ambiguous DMA makes relocation unsupported",
        )?
    }
    if detailed {
        report["memory_validation"]["incomplete"] = json!(validation.invalid());
    }
    report["eligibility"] = integrity::eligibility(&report);
    evidence::annotate(&mut report);
    report["recommendations"] = recommendations::make(&report);
    Ok(report)
}
