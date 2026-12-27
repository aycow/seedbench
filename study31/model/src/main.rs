//! Independent fixed-path estimator. No board access, packet decoder or case names.
mod reader;
use reader::Trace;
use seed_timing::{
    architecture::{config, Profile},
    ensure,
    memory::{attributes, region, Memory},
    pipeline::{index, Score},
    predicate::Predicates,
    trace::{Event, Op, Symbol},
    Result,
};
use serde_json::{json, Value};
use std::sync::Arc;
use std::{
    collections::BTreeMap,
    io::{self, BufRead},
    path::Path,
    time::Instant,
};
#[derive(Clone, Copy, Default)]
struct Beat {
    addr: u32,
    w: u8,
    cache: bool,
    flash: bool,
    wa: bool,
    wb: bool,
    store: bool,
}
#[derive(Clone, Copy)]
struct Slot {
    id: u16,
    offset: u32,
    n: u16,
    skip: bool,
    it: bool,
}
struct Window {
    header_ns: u64,
    unpriced: u64,
    ops: Arc<Vec<Op>>,
    symbols: Arc<Vec<Symbol>>,
    beats: Vec<Beat>,
    slots: Vec<Slot>,
    head: Value,
    marks: Vec<usize>,
    irq: Vec<(usize, u32)>,
}
#[cfg(not(windows))]
fn verified(path: &Path, elf: &Path) -> Result<Trace> {
    Trace::open(path, Some(elf))
}
#[cfg(windows)]
fn verified(path: &Path, elf: &Path) -> Result<Trace> {
    use std::{
        cell::RefCell,
        fs::{File, OpenOptions},
        os::windows::fs::OpenOptionsExt,
        path::PathBuf,
    };
    // One immutable open image. Disallow deletion and writes for the lifetime of this session.
    thread_local! {static LAST:RefCell<Option<(PathBuf,File,Value)>>=const{RefCell::new(None)};}
    LAST.with(|c| {
        let mut state = c.borrow_mut();
        let key = elf.canonicalize()?;
        if let Some((prev, _, hash)) = &*state {
            if key == *prev {
                let tr = Trace::open(path, None)?;
                ensure(
                    &tr.head["firmware"]["sha256"] == hash,
                    "ELF fingerprint mismatch",
                )?;
                return Ok(tr);
            }
        }
        let lock = OpenOptions::new().read(true).share_mode(1).open(&key)?;
        let tr = Trace::open(path, Some(&key))?;
        *state = Some((key, lock, tr.head["firmware"]["sha256"].clone()));
        Ok(tr)
    })
}
fn decode(path: &Path, elf: &Path) -> Result<Window> {
    let start = Instant::now();
    let mut tr = verified(path, elf)?;
    let p = Profile::default();
    ensure(
        tr.head["mode"] == "full" && tr.head["returns"] == 1,
        "need one full callback",
    )?;
    let mut pred = Predicates::new(&tr.head)?;
    use seed_timing::integrity::{Effect, Validation};
    let mut validation = Validation::default();
    let mut accesses = Vec::new();
    let ops = tr.ops.clone();
    let mut seen = vec![false; ops.len()];
    let mut unpriced = 0;
    let mut observed = 0u64;
    let mut entries = vec![(u32::MAX, 0usize); 2048];
    let mut entry = 0;
    let mut return_pc = 0;
    let mut search = |pc: u32| -> Result<usize> {
        let e = &mut entries[((pc >> 1) & 2047) as usize];
        if e.0 != pc || pc == u32::MAX {
            *e = (
                pc,
                ops.binary_search_by_key(&pc, |o| o.pc)
                    .map_err(|_| "unknown PC")?,
            );
        }
        Ok(e.1)
    };
    let mut pending = Vec::new();
    let cap = tr.head["observed_slots"].as_u64().unwrap_or(0).min(600000) as usize;
    let mut slots = Vec::with_capacity(cap);
    let mut beats = Vec::with_capacity(cap / 2);
    let mut marks = vec![];
    let mut irq = vec![];
    let mut inside = false;
    let mut complete = false;
    let callback = tr.head["callback"].clone();
    let header_ns = start.elapsed().as_nanos() as u64;
    tr.stream(|Event(tag, a, b, c, v)| {
        match tag {
            5 => {
                ensure(irq.len() < 8192, "IRQ limit")?;
                pred.entry();
                irq.push((slots.len(), a))
            }
            6 => {
                ensure(irq.len() < 8192, "IRQ limit")?;
                pred.exit();
                irq.push((slots.len(), 0))
            }
            7 => {
                ensure(!complete && !inside && callback == a, "ambiguous entry")?;
                entry = a;
                return_pc = b;
                inside = true;
            }
            8 => {
                ensure(inside && a == return_pc, "ambiguous exit")?;
                inside = false;
                complete = true;
            }
            12 => {
                let id = search(a)?;
                ensure(
                    ops[id].size == b && ops[id].code == c,
                    "instruction bytes changed",
                )?;
                seen[id] = true;
            }
            20..=23 => {
                ensure(
                    pending.len() < 8192
                        && matches!(c, 1 | 2 | 4 | 8)
                        && b.checked_add(c - 1).is_some(),
                    "access",
                )?;
                if tag % 2 == 1
                    && !ops.is_empty()
                    && b <= ops.last().unwrap().pc.saturating_add(3)
                    && b + (c - 1) >= ops[0].pc
                {
                    let i = ops.partition_point(|o| o.pc <= b + (c - 1));
                    ensure(
                        i == 0 || ops[i - 1].pc + ops[i - 1].size <= b,
                        "write to executable code",
                    )?;
                }
                accesses.push(Event(tag, a, b, c, v));
                let (cache, wb, wa) = attributes(b, &p);
                pending.push((
                    a,
                    Beat {
                        addr: b,
                        cache,
                        wb,
                        wa,
                        flash: region(b) == "Flash",
                        w: c as u8,
                        store: tag % 2 == 1,
                    },
                    v,
                ));
            }
            2 => return Err("filtered trace".into()),
            1 => {
                let mut pc = a;
                let mut ix = 0;
                observed += b as u64;
                if inside && slots.is_empty() {
                    ensure(pc == entry, "callback entry mismatch")?;
                }
                let first = search(pc)?;
                for id in first..first + b as usize {
                    let op = ops.get(id).ok_or("missing instruction")?;
                    ensure(op.pc == pc, "instruction gap")?;
                    ensure(
                        matches!(
                            region(op.pc),
                            "Flash" | "ITCM" | "AXI" | "SRAM1" | "SRAM2" | "SRAM3" | "SRAM4"
                        ),
                        "unsupported instruction region",
                    )?;
                    let (it, skip) = pred.advance(op)?;
                    let offset = beats.len();
                    let start = ix;
                    while let Some(&(ip, x, _)) = pending.get(ix) {
                        if ip != pc && !(op.size == 4 && ip == pc + 2) {
                            break;
                        }
                        if inside {
                            let area = region(x.addr);
                            ensure(
                                !matches!(area, "SDRAM" | "QSPI" | "Other")
                                    && area == region(x.addr + (x.w as u32 - 1)),
                                "unsupported memory (SDRAM, QSPI, unknown, or cross-region)",
                            )?;
                            if x.addr == 0xe0001004 && !x.store && x.w == 4 {
                                ensure(marks.len() < 128, "excessive DWT sampling")?;
                                marks.push(slots.len())
                            } else if matches!(area, "PPB" | "MMIO") {
                                unpriced += 1;
                            }
                            beats.push(x);
                        }
                        ix += 1;
                    }
                    if inside {
                        if start != ix
                            || matches!(
                                op.kind.as_str(),
                                "load"
                                    | "store"
                                    | "multiple"
                                    | "stack"
                                    | "exclusive"
                                    | "return"
                                    | "branch"
                            )
                        {
                            validation.check(
                                op,
                                if skip {
                                    Effect::Failed
                                } else if it {
                                    Effect::Passed
                                } else {
                                    Effect::Unconditional
                                },
                                &accesses[start..ix],
                            )?;
                        }
                        ensure(slots.len() < 600000 && beats.len() < 800000, "window cap")?;
                        slots.push(Slot {
                            id: id as u16,
                            offset: offset as u32,
                            n: (beats.len() - offset) as u16,
                            it,
                            skip,
                        })
                    }
                    pc = pc.checked_add(op.size).ok_or("pc")?;
                }
                ensure(ix == pending.len(), "orphan data")?;
                pending.clear();
                accesses.clear();
            }
            _ => {}
        }
        Ok(())
    })?;
    validation.boundary("capture");
    ensure(!validation.invalid(), "incomplete memory observation")?;
    pred.finish()?;
    ensure(
        complete && !slots.is_empty() && pred.unresolved == 0 && pending.is_empty(),
        "incomplete or ambiguous",
    )?;
    ensure(
        tr.head["observed_slots"] == observed && seen.iter().all(|v| *v),
        "incomplete instruction observations",
    )?;
    Ok(Window {
        header_ns,
        unpriced,
        symbols: tr.symbols,
        ops,
        beats,
        slots,
        head: tr.head,
        marks,
        irq,
    })
}
#[derive(Clone, Copy, Default)]
struct Line {
    tag: u32,
    dirty: bool,
    valid: bool,
}
struct Cache {
    sets: Vec<[Line; 4]>,
    ways: usize,
    miss: u64,
    dirty: u64,
}
impl Cache {
    fn new(ways: usize) -> Self {
        Self {
            sets: vec![[Line::default(); 4]; 512 / ways],
            ways,
            miss: 0,
            dirty: 0,
        }
    }
    fn touch(&mut self, a: u32, write: bool, alloc: bool) -> (bool, bool) {
        let tag = a / 32;
        let s = tag as usize % self.sets.len();
        let set = &mut self.sets[s][..self.ways];
        if set[0].valid && set[0].tag == tag {
            set[0].dirty |= write;
            return (false, false);
        }
        let hit = set.iter().position(|l| l.valid && l.tag == tag);
        if hit.is_none() {
            self.miss += 1;
            if !alloc {
                return (true, false);
            }
        }
        let pos = hit.unwrap_or(self.ways - 1);
        let old = set[pos];
        let wb = hit.is_none() && old.dirty;
        self.dirty += wb as u64;
        set[..=pos].rotate_right(1);
        set[0] = Line {
            tag,
            valid: true,
            dirty: write || hit.is_some() && old.dirty,
        };
        (hit.is_none(), wb)
    }
}
const ALU: usize = 0;
const LSU: usize = 1;
const FP: usize = 2;
const MUL: usize = 3;
const DIV: usize = 4;
const BR: usize = 5;
const CTRL: usize = 6;
const NAMES: [&str; 7] = ["ALU", "LSU", "FP", "MAC", "DIV", "branch", "control"];
fn mask(reg: &str) -> u64 {
    if let Some(s) = reg.strip_prefix('d') {
        if let Ok(i) = s.parse::<u32>() {
            if i < 16 {
                return 3u64 << (16 + i * 2);
            }
        }
    }
    1 << index(reg)
}
#[derive(Clone, Copy, Default)]
struct Rule {
    unit: usize,
    lat: u64,
    ii: u64,
    read: u64,
    write: u64,
    addr: u64,
    mac: u64,
    barrier: bool,
    store: bool,
    indirect: bool,
    wide: bool,
    vlist: bool,
    scalar_list: bool,
    fp_data: bool,
    paired_dest: bool,
    product: bool,
    dp: bool,
    divfp: bool,
    dp_issue: bool,
    dp_mul: bool,
    strb: bool,
    branch: bool,
}
fn rule(op: &Op, fp: bool, v: u32) -> Result<Rule> {
    let mut r = Rule {
        lat: 1,
        ii: 1,
        ..Default::default()
    };
    let name = op.op.as_str();
    let dp = name.contains("f64");
    let (unit, lat, ii) = match op.kind.as_str() {
        _ if v >= 16
            && name.starts_with("vrint")
            && (name.ends_with(".f32") || name.ends_with(".f64")) =>
        {
            (FP, 3, 1)
        }
        "mac" | "multiply" => (MUL, 2, 1),
        "divide" => {
            if name.starts_with('s') {
                (DIV, 12, 12)
            } else {
                (DIV, 11, 11)
            }
        }
        "saturate" => (MUL, if name.starts_with("ssat") { 3 } else { 2 }, 1),
        "simd" => (MUL, 1, 1),
        "load" | "store" | "multiple" | "stack" | "exclusive" => (LSU, 2, 1),
        "return" | "call" | "branch" => (BR, 1, 1),
        "barrier" | "system" => (CTRL, 1, 1),
        "predicate" | "integer" | "logical" | "shift" => (ALU, 1, 1),
        "unknown" if name.starts_with("smuad") => (MUL, 2, 1),
        "unknown"
            if [
                "uxt", "sxt", "rev", "rbit", "bfi", "bfc", "ubfx", "sbfx", "clz", "nop", "tst",
                "teq", "eor", "bic", "orr", "and", "mvn", "ror",
            ]
            .iter()
            .any(|s| name.starts_with(s)) =>
        {
            (ALU, 1, 1)
        }
        _ => {
            let (_, mut lat, mut ii) = seed_timing::pipeline::rule(op, false)
                .ok_or_else(|| format!("unsupported {name}"))?;
            if fp {
                (lat, ii) = match op.kind.as_str() {
                    "fmac" if !dp => (4, 1),
                    "divfp" if !dp => (18, 16),
                    "sqrtfp" if !dp => (16, 16),
                    "comparefp" if name == "vmrs" => (2, 1),
                    _ if name.starts_with("vmov") && !op.args.starts_with('s') => (2, 1),
                    _ => (lat, ii),
                }
            }
            (FP, lat, ii)
        }
    };
    r.unit = unit;
    r.vlist = (name.starts_with("vldm") || name.starts_with("vstm")) && op.args.contains('!');
    r.paired_dest = op.args.contains("lsl");
    r.product = name == "vmul.f32";
    r.fp_data = matches!(op.kind.as_str(), "float" | "fmul" | "fmac") && name.ends_with(".f32");
    r.dp = dp;
    r.divfp = op.kind == "divfp";
    r.dp_issue = dp && matches!(op.kind.as_str(), "fmac" | "fmul" | "float");
    r.dp_mul = dp && op.kind == "fmul";
    r.strb = name.starts_with("strb");
    r.branch = op.kind == "branch";
    r.lat = lat;
    r.ii = ii;
    if v >= 17 && dp && unit == FP {
        (r.lat, r.ii) = match op.kind.as_str() {
            "fmac" => (10, 8),
            "fmul" => (6, 4),
            "float" => (4, 2),
            _ => (lat, ii),
        }
    }
    if v >= 19 && name == "vmrs" {
        r.ii = 3;
        r.lat = 3
    }
    if matches!(v, 20..=23 | 25 | 27..=31) && unit == LSU && op.args.starts_with('d') {
        r.ii = 2;
        r.lat += 1
    }
    if v >= 27 && (name == "vpush" || name == "vpop") {
        r.lat += 2;
        r.ii += 2
    }
    if v >= 28 && unit == FP && name == "vmov" && op.args.contains('d') {
        r.lat = 3;
        r.ii = 2
    }
    if v >= 29 && unit == LSU && op.args.starts_with('d') {
        r.lat += 1;
        r.ii += 1
    }
    for s in &op.read {
        r.read |= mask(s)
    }
    for s in &op.write {
        r.write |= mask(s)
    }
    if op.kind == "saturate" {
        if let Some(s) = op.args.split(',').nth(2) {
            r.read |= mask(s.trim())
        }
    }
    if name.starts_with("mov") || name.starts_with("add") || name.starts_with("sub") {
        if !name.split('.').next().unwrap().ends_with('s') {
            r.write &= !(1 << 48)
        }
    }
    if let Some((_, tail)) = op.args.split_once('[') {
        for x in tail
            .split([',', ']', ' '])
            .filter(|x| !x.is_empty())
            .take(1)
        {
            r.addr |= mask(x) & r.read
        }
    }
    if op.kind == "fmac" && !dp && fp {
        r.mac = r.write & r.read
    }
    if op.kind == "mac" {
        r.mac = mask(op.args.rsplit(',').next().unwrap().trim()) & r.read
    }
    r.indirect = name == "bx" || name == "blx" || op.kind == "return";
    r.store = op.kind == "store";
    r.barrier = op.kind == "barrier";
    r.wide = op.size == 4;
    Ok(r)
}
fn max_ready(times: &[u64; 64], mut bits: u64) -> u64 {
    let mut t = 0;
    while bits != 0 {
        t = t.max(times[bits.trailing_zeros() as usize]);
        bits &= bits - 1
    }
    t
}
#[derive(Default)]
struct Front {
    start: u64,
    base: u64,
    fp_store: bool,
    unit: usize,
    writes: u64,
    valid: bool,
    wide: bool,
}
fn legacy(w: &Window, p: &Profile, warm: usize, over: u64) -> Result<u64> {
    let cfg = config(&w.head, p)?;
    let mut m = Memory::new(p, &w.head, &cfg);
    let mut t = 0;
    for _ in 0..=warm {
        let mut s = Score::default();
        s.timeline_limit = Some(0);
        for x in &w.slots {
            let op = &w.ops[x.id as usize];
            let f = m.access(op.pc, op.size, false, true, s.cycles);
            let mut a = 0;
            for b in &w.beats[x.offset as usize..x.offset as usize + x.n as usize] {
                a += m.access(b.addr, b.w as u32, b.store, false, s.cycles + f + a)
            }
            if x.skip {
                s.suppressed(op, p, f)
            } else {
                s.issue_slot(op, p, f, a, x.n as usize, x.it)
            }
        }
        t = s.cycles
    }
    Ok(t + over)
}

const FORWARD_DEST: u64 = 1;
const FORWARD_BASE: u64 = 2;
const LATE_STORE: u64 = 4;
const POP_PC: u64 = 8;
const FMA_INTERLOCK: u64 = 16;
const VMOV_INTERLOCK: u64 = 32;
const CALL: u64 = 64;
const VDIV_INTERLOCK: u64 = 128;
const FMA_LAT: u64 = 256;
const FUSED: u64 = 512;
const VLIST: u64 = 1024;
const SHIFT_DEST: u64 = 2048;
const WRITEBACK: u64 = 4096;
const ACTIVE: u64 = LATE_STORE
    | POP_PC
    | FMA_INTERLOCK
    | VMOV_INTERLOCK
    | VDIV_INTERLOCK
    | FUSED
    | VLIST
    | SHIFT_DEST
    | WRITEBACK;

// Orthogonal M31 diagnostics. Each bit acts on decoded operands only.
const LIST_REGS: u64 = 1 << 13;
const SHORT_LOAD: u64 = 1 << 14;
const SHORT_STORE: u64 = 1 << 15;
const STORE_RESULT: u64 = 1 << 16;
const FP_PAIRS: u64 = 1 << 17;
const MOV_ISSUE: u64 = 1 << 18;
const FP_FORWARD: u64 = 1 << 19;
const LIST_PENDING: u64 = 1 << 20;
const SCALAR_II: u64 = 1 << 21;
const FP_ADDR: u64 = 1 << 22;
const STRICT_STORE: u64 = 1 << 23;
const FP_INPUT: u64 = 1 << 24;
const LIST_ONLY: u64 = 1 << 25;
const LOAD_SETUP: u64 = 1 << 26;
const STORE_SETUP: u64 = 1 << 27;
const STORE_PORT: u64 = 1 << 28;
const VECTOR_TURN: u64 = 1 << 29;
const LIMITED_PAIR: u64 = 1 << 30;
const LOAD_MUL: u64 = 1 << 31;
const LOAD_ARITH: u64 = 1 << 32;
// The transfer panel identifies three cycles per sample for direct copies
// and four for VMUL.F32 paths. Keep the multi-register schedule. Restrict
// forwarding to simple multiply consumers and list-store data.
const V31: u64 = ACTIVE
    | LIST_REGS
    | SHORT_LOAD
    | SHORT_STORE
    | STORE_RESULT
    | STRICT_STORE
    | LIST_ONLY
    | LOAD_SETUP
    | LOAD_MUL;

// VLDM/VSTM data registers can be absent from the producer's read/write sets.
// Read the verified Thumb halfwords. D registers alias two adjacent S words.
// Returns the mask in the same (R0..R15, S0..S31) space as index().
fn vector_mask(code: u32, load: bool) -> Result<u64> {
    let d = (code >> 6) & 1;
    let first = (code >> 28) * 2;
    let count = (code >> 16) & 255;
    let double = code & (1 << 24) != 0;
    let start = first + if double { d * 32 } else { d };
    ensure(
        code & 0x0e00fe00 == 0x0a00ec00
            && (code & 16 != 0) == load
            && count > 0
            && start + count <= 32
            && (!double || count % 2 == 0),
        "invalid FP register list",
    )?;
    Ok(((1u64 << count) - 1) << (16 + start))
}

fn transfer(rule: &mut Rule, op: &Op, fixes: u64) -> Result<()> {
    let load = op.op.starts_with("vldm");
    if !load && !op.op.starts_with("vstm") {
        return Ok(());
    }
    let bits = vector_mask(op.code, load)?;
    rule.scalar_list = bits.count_ones() == 1;
    if load {
        rule.write |= bits
    } else {
        rule.read |= bits;
        rule.store = true
    }
    let base = 1u64 << (op.code & 15);
    rule.addr |= base;
    // A one-word list is a post-indexed scalar transfer. Keep the wider
    // setup and writeback rules for multiword operations.
    if bits.count_ones() == 1 && fixes & (if load { SHORT_LOAD } else { SHORT_STORE }) != 0 {
        rule.vlist = false;
    }
    Ok(())
}

fn run(
    fixes: u64,
    w: &Window,
    v: u32,
    mode: u32,
    warm: usize,
    over: u64,
    limit: usize,
    audio: bool,
    seed: &Value,
    counts: &[u64],
) -> Result<Value> {
    let p = Profile::default();
    let start = Instant::now();
    if v == 1 {
        let cost = legacy(w, &p, warm, over)?;
        return Ok(json!({"cycles":cost,"ns":start.elapsed().as_nanos()}));
    }
    let cfg = config(&w.head, &p)?;
    let mut m = Memory::new(&p, &w.head, &cfg);
    let mut ic = Cache::new(2);
    let mut dc = Cache::new(4);
    for (k, c) in [("i", &mut ic), ("d", &mut dc)] {
        if let Some(lines) = seed[k].as_array() {
            ensure(lines.len() <= 512, "seed capacity")?;
            for a in lines {
                let addr = u32::try_from(a.as_u64().ok_or("seed address")?)?;
                ensure(attributes(addr, &p).0 && addr % 32 == 0, "seed line")?;
                c.touch(addr, false, true);
            }
        }
    }
    let mut btb = vec![(0u32, 0u32, 1u8); 256];
    let mut local = [0usize; 256];
    let mut patterns = [1u8; 1024];
    let mut rules = vec![Rule::default(); w.ops.len()];
    for x in &w.slots {
        if rules[x.id as usize].ii == 0 {
            let op = &w.ops[x.id as usize];
            let mut rule = rule(op, v >= 6 && v != 12, v)?;
            if fixes & LIST_REGS != 0 {
                transfer(&mut rule, op, fixes)?;
            }
            if fixes & FMA_INTERLOCK != 0 && op.kind == "fmac" && op.op.contains("f32") {
                rule.ii = 2;
            }
            if fixes & VMOV_INTERLOCK != 0 && op.op == "vmov" && !op.args.contains('d') {
                rule.lat = 3;
                rule.ii = if fixes & MOV_ISSUE != 0 { 1 } else { 2 };
            }
            if fixes & FMA_LAT != 0 && op.kind == "fmac" && op.op.contains("f32") {
                rule.lat += 1;
            }
            if fixes & FUSED != 0
                && op.kind == "fmac"
                && op.op.starts_with("vf")
                && op.op.contains("f32")
            {
                rule.lat += 1;
            }
            if fixes & VLIST != 0
                && !(rule.scalar_list
                    && (fixes & SCALAR_II != 0
                        || if rule.store {
                            fixes & STORE_SETUP != 0
                        } else {
                            fixes & LOAD_SETUP != 0
                        }))
                && (op.op.starts_with("vldm") || op.op.starts_with("vstm"))
            {
                rule.ii += 1;
                rule.lat += 1;
            }
            rules[x.id as usize] = rule;
        }
    }
    let mut evolution = vec![];
    let mut timeline = vec![];
    let mut bracket = vec![];
    let mut costs = vec![0; w.ops.len()];
    let mut result = 0;
    let mut final_miss = (0, 0, 0);
    let mut pairs = 0;
    let mut redirects = 0;
    let ic_on = !matches!(mode, 2 | 4);
    let dc_on = !matches!(mode, 3 | 4);
    for iteration in 0..=warm {
        pairs = 0;
        redirects = 0;
        if mode == 9 {
            ic = Cache::new(2)
        }
        let prev = (ic.miss, dc.miss, dc.dirty);
        let mut reg = [0u64; 64];
        let mut from_load = 0;
        let mut product = 0;
        let mut multiplied = 0;
        let mut acc = 0;
        let mut fwd_fp = 0;
        let mut unit = [0u64; 7];
        let mut prior = Front::default();
        let (mut issue, mut end, mut line) = (0u64, 0u64, u32::MAX);
        let mut stores = [(u32::MAX, 0u64); 64];
        let mut buffered = [0u64; 4];
        let mut wi = 0;
        let mut timestamps = vec![];
        let mut fetch_end = 0;
        for (pos, x) in w.slots.iter().enumerate() {
            let previous_end = end;
            let op = &w.ops[x.id as usize];
            let mut r = rules[x.id as usize];
            let pc = op.pc;
            let next = pc + op.size;
            let mem = &w.beats[x.offset as usize..x.offset as usize + x.n as usize];
            let mut f = 0;
            let mut data = 0;
            let mut alias = 0;
            if v < 3 {
                f = m.access(pc, op.size, false, true, issue)
            } else if pc >= 0x10000 {
                for group in pc / 8..=(next - 1) / 8 {
                    if line == group {
                        continue;
                    }
                    let sequential = line.wrapping_add(1) == group;
                    if matches!(v, 22 | 23) && !sequential && line != u32::MAX && group % 4 == 0 {
                        f += 1;
                    }
                    line = group;
                    if !ic_on {
                        f += if sequential { 3 } else { 5 }
                    } else if ic.touch(group * 8, false, true).0 {
                        f += if sequential { 4 } else { 7 }
                    }
                }
            }
            if x.skip {
                issue += f + 1;
                prior.valid = false;
                end = end.max(issue);
                if iteration == warm {
                    costs[x.id as usize] += end - previous_end;
                }
                continue;
            }
            if r.barrier {
                issue = issue.max(end).max(*buffered.iter().max().unwrap());
                prior.valid = false
            }
            for b in mem {
                let a = b.addr;
                if !b.store {
                    for word in a / 4..=(a + b.w as u32 - 1) / 4 {
                        let key = (word % 64) as usize;
                        if stores[key].0 == word {
                            alias = alias.max(stores[key].1)
                        }
                    }
                }
                if v < 4 {
                    data += m.access(a, b.w as u32, b.store, false, issue);
                    continue;
                }
                let (cache, wb, wa) = (b.cache, b.wb, b.wa);
                let last = a + b.w as u32 - 1;
                if b.store && (0xe000ef50..=0xe000ef78).contains(&a) {
                    return Err("in-window cache maintenance unsupported".into());
                }

                if cache && dc_on {
                    for tag in a / 32..=last / 32 {
                        let (miss, dirty) = dc.touch(tag * 32, b.store && wb, !b.store || wa);
                        if miss {
                            data += if v < 5 {
                                12
                            } else if b.flash {
                                7
                            } else {
                                5
                            }
                        }
                        if dirty {
                            data += 4
                        }
                    }
                } else if !matches!(region(a), "DTCM" | "ITCM") {
                    data += match region(a) {
                        "PPB" | "MMIO" => {
                            if v >= 7 {
                                3
                            } else {
                                1
                            }
                        }
                        "SRAM1" | "SRAM2" | "SRAM3" | "SRAM4" if v >= 5 => 11,
                        _ => {
                            if v >= 5 {
                                8
                            } else {
                                3
                            }
                        }
                    };
                }
                if a / 4 != last / 4 && b.w <= 4 {
                    data += 1
                }
            }
            let beats = x.n as u64;
            if beats > 1 {
                let more = beats - 1;
                r.lat += more;
                r.ii += more
            }
            if r.store && v >= 5 && data > 0 {
                alias = alias.max(buffered[wi]);
                buffered[wi] = issue.max(alias) + data;
                wi = (wi + 1) % 4;
                data = 0;
            }
            let flag = 1u64 << 48;
            let fold = r.unit == BR
                && !r.indirect
                && r.branch
                && prior.writes & flag != 0
                && f == 0
                && v != 10;
            let loop_back =
                fold && pos + 1 < w.slots.len() && w.ops[w.slots[pos + 1].id as usize].pc < pc;
            let dual = prior.valid
                && !(fixes & STORE_PORT != 0 && prior.fp_store && r.unit == LSU && !r.store)
                && !(fixes & VECTOR_TURN != 0
                    && r.unit == ALU
                    && prior.unit == ALU
                    && prior.wide
                    && r.wide)
                && f == 0
                && data == 0
                && v != 10
                && r.unit != CTRL
                && prior.unit != CTRL
                && (prior.unit != r.unit || r.unit == ALU || r.unit == LSU && beats == 1)
                && !(matches!(v, 20..=23 | 25 | 27..=31) && r.unit == LSU && r.ii > 1)
                && prior.unit != BR
                && (!prior.wide || !r.wide || prior.base / 8 == pc as u64 / 8 || v >= 8)
                && (prior.writes & r.write & !flag) == 0
                && (fixes & FP_PAIRS != 0
                    || (fixes & LIMITED_PAIR != 0
                        && prior.unit == FP
                        && r.unit == LSU
                        && r.store
                        && prior.writes & r.read != 0)
                    || !(prior.unit == LSU && r.unit == FP || prior.unit == FP && r.unit == LSU))
                && !(r.unit == BR && !fold);
            let dual = dual || (loop_back && prior.unit != CTRL);
            let dual = dual && !(v >= 28 && r.unit == FP && r.dp);
            let candidate = if dual { prior.start } else { issue };
            let fast = if r.unit == ALU || (r.store && !(v >= 27 && r.strb)) {
                from_load & !r.addr
            } else {
                0
            };
            let transfer_to_fp =
                if (fixes & LOAD_MUL != 0 && r.product) || (fixes & LOAD_ARITH != 0 && r.fp_data) {
                    from_load & (u64::from(u32::MAX) << 16)
                } else {
                    0
                };
            let forward = fast | transfer_to_fp | (r.mac & acc) | if fold { flag } else { 0 };
            let chain = (fwd_fp & r.mac)
                | if fixes & FP_INPUT != 0 && r.fp_data {
                    product & r.read
                } else {
                    0
                };
            let late = if fixes & LATE_STORE != 0 && r.store {
                r.read
                    & (if fixes & LIST_ONLY != 0 && !r.scalar_list {
                        multiplied
                    } else {
                        product
                    })
                    & !r.addr
            } else {
                0
            };
            let mut bound = max_ready(&reg, r.read & !forward & !chain & !late)
                .max(max_ready(&reg, late).saturating_sub(2))
                .max(max_ready(&reg, r.read & forward).saturating_sub(1))
                .max(max_ready(&reg, chain).saturating_sub(1));
            // WAW protects completion order without requiring a second RAW-like stall.
            bound = bound.max(
                max_ready(
                    &reg,
                    r.write
                        & !flag
                        & if fixes & FORWARD_DEST != 0 || fixes & SHIFT_DEST != 0 && r.paired_dest {
                            !(fast & r.read)
                        } else {
                            u64::MAX
                        },
                )
                .saturating_sub(r.lat.saturating_sub(1)),
            );
            if r.addr != 0 {
                let when = max_ready(&reg, r.addr);
                bound = bound.max(
                    when + u64::from(
                        when != 0
                            && r.addr & from_load == 0
                            && fixes & FORWARD_BASE == 0
                            && !(fixes & FP_ADDR != 0 && r.unit == LSU && op.op == "vldr"),
                    ),
                )
            }
            let occupancy = if dual && prior.unit == r.unit && matches!(r.unit, ALU | LSU) {
                0
            } else {
                unit[r.unit]
            };
            let t = candidate.max(occupancy).max(bound).max(alias) + f;
            let co = dual && t == prior.start;
            if co {
                pairs += 1
            }
            let done = t + r.lat + data;
            let busy = r.ii + if r.unit == LSU { data } else { 0 };
            unit[r.unit] = t + busy;
            let mut bits = r.write;
            while bits != 0 {
                reg[bits.trailing_zeros() as usize] = done;
                bits &= bits - 1
            }
            multiplied = (multiplied & !r.write) | if r.product { r.write } else { 0 };
            product = (product & !r.write)
                | if r.unit == FP
                    && (r.product
                        || (fixes & STORE_RESULT != 0
                            && !r.dp
                            && (fixes & STRICT_STORE == 0 || r.fp_data)))
                {
                    r.write
                } else {
                    0
                };
            from_load = (from_load & !r.write) | if r.unit == LSU { r.write } else { 0 };
            fwd_fp = (fwd_fp & !r.write)
                | if r.unit == FP && (r.mac != 0 || (fixes & FP_FORWARD != 0 && !r.dp)) {
                    r.write
                } else {
                    0
                };
            acc = (acc & !r.write) | if r.unit == MUL { r.write } else { 0 };
            for b in mem {
                if b.store {
                    for word in b.addr / 4..=(b.addr + b.w as u32 - 1) / 4 {
                        stores[(word % 64) as usize] = (word, t + 1)
                    }
                }
            }
            prior = Front {
                start: t,
                unit: r.unit,
                writes: r.write,
                valid: !co && !x.it && r.ii == 1 && data == 0,
                wide: r.wide,
                base: pc as u64,
                fp_store: r.store && r.unit == LSU && r.read & (u64::from(u32::MAX) << 16) != 0,
            };
            issue = t + 1;
            if v >= 18 && v != 24 && r.unit == FP && r.dp_issue {
                issue = t + if v == 23 { r.lat } else { r.ii };
            }
            if v >= 30 && r.unit == FP && r.dp_mul {
                issue = t + r.lat;
            }
            if fixes & WRITEBACK != 0 && r.vlist && fixes & LIST_PENDING == 0 {
                issue = t + r.ii;
            }
            if fixes & POP_PC != 0 && r.indirect && beats > 1 {
                issue = t + r.ii;
            }
            if fixes & VDIV_INTERLOCK != 0 && r.unit == FP && r.divfp {
                issue = t + r.ii;
            }
            if (fixes & CALL != 0 || matches!(v, 21 | 22 | 23 | 26 | 31))
                && (r.indirect || op.kind == "call")
            {
                issue += 1;
            }
            let post = t + 1;
            end = end.max(done).max(issue);
            if r.unit == BR && pos + 1 < w.slots.len() {
                let dest = w.ops[w.slots[pos + 1].id as usize].pc;
                let taken = dest != next;
                let state = &mut btb[(pc / 2 % 256) as usize];
                if state.0 != pc {
                    *state = (pc, 0, 1)
                }
                // Two-level local-history alternative. Preserve V8 as control.
                let j = (pc / 2 % 256) as usize;
                let h = j * 4 + local[j];
                let predicted = if v == 14 && !r.indirect {
                    patterns[h] >= 2
                } else {
                    state.2 >= 2
                };
                if v == 14 {
                    local[j] = (local[j] * 2 + usize::from(taken)) & 3;
                    patterns[h] = if taken {
                        (patterns[h] + 1).min(3)
                    } else {
                        patterns[h].saturating_sub(1)
                    };
                }
                if v >= 8 && (predicted != taken || taken && state.1 != dest) {
                    issue += if r.indirect {
                        3
                    } else if v == 15 {
                        4
                    } else {
                        2
                    };
                    redirects += 1
                }
                if taken {
                    state.1 = dest;
                    state.2 = (state.2 + 1).min(3);
                    line = u32::MAX
                } else {
                    state.2 = state.2.saturating_sub(1)
                }
            }
            if iteration == warm {
                costs[x.id as usize] += end - previous_end;
            }
            if (audio || v >= 13) && w.marks.contains(&pos) {
                timestamps.push(done)
            }
            if iteration == warm && timeline.len() < limit {
                timeline.push(json!({"pc":format!("{pc:#x}"),"op":format!("{} {}",op.op,op.args),"unit":NAMES[r.unit],"issue":t,"done":done,"wait":(t-f).saturating_sub(candidate),"mem":f,"data":data,"branch":if r.unit==BR{issue-post}else{0},"bound":bound,"busy":busy,"pair":co}))
            }
            fetch_end = issue;
        }
        result = end.max(fetch_end);
        bracket = timestamps;
        evolution.push(result);
        final_miss = (ic.miss - prev.0, dc.miss - prev.1, dc.dirty - prev.2);
    }
    if audio {
        ensure(bracket.len() == 4, "expected four DWT reads")?
    }
    let inner = if v >= 13 && bracket.len() == 2 {
        bracket[1].checked_sub(bracket[0])
    } else {
        None
    };
    let observed = if audio {
        bracket[3].checked_sub(bracket[0]).ok_or("stamp sequence")?
    } else {
        result + over
    };
    Ok(
        json!({"hotspots":hotspots(w,&costs,counts),"cycles":observed,"inner":inner,"scope":result,"dwt":bracket,"history":evolution,"pairs":pairs,"redirects":redirects,"miss":final_miss,"ns":start.elapsed().as_nanos(),"steps":timeline}),
    )
}

// Attribute increments of the modeled completion frontier, avoiding double-counting overlaps.
fn hotspots(w: &Window, costs: &[u64], counts: &[u64]) -> Vec<Value> {
    let mut values = BTreeMap::<u32, (&str, u64, u64)>::new();
    for (i, op) in w.ops.iter().enumerate() {
        if costs[i] == 0 && counts[i] == 0 {
            continue;
        }
        let index = w.symbols.partition_point(|s| (s.address & !1) <= op.pc);
        let (base, name) = index
            .checked_sub(1)
            .map(|j| &w.symbols[j])
            .filter(|s| op.pc - (s.address & !1) < s.size)
            .map(|s| (s.address & !1, s.name.as_str()))
            .unwrap_or((op.pc, ""));
        let entry = values.entry(base).or_insert((name, 0, 0));
        entry.1 += costs[i];
        entry.2 += counts[i];
    }
    let mut sorted = values.into_iter().collect::<Vec<_>>();
    sorted.sort_unstable_by_key(|(pc, (_, cost, _))| (std::cmp::Reverse(*cost), *pc));
    sorted.into_iter().take(64).map(|(pc,(name,cycles,instructions))|{
        let pc=format!("{pc:#010x}");
        json!({"pc":pc,"name":if name.is_empty(){pc.as_str()}else{name},"cycles":cycles,"instructions":instructions})
    }).collect()
}
fn prepare(q: &Value) -> Result<(Window, u64)> {
    let start = Instant::now();
    let w = decode(
        Path::new(q["trace"].as_str().ok_or("trace")?),
        Path::new(q["elf"].as_str().ok_or("elf")?),
    )?;
    Ok((w, start.elapsed().as_nanos() as u64))
}
fn request(q: &Value, w: Window, parsed: u64) -> Result<Value> {
    let start = Instant::now();
    let audio = q["audio"] == true;
    let clock = config(&w.head, &Profile::default())?;
    ensure(
        clock["core_hz"] == 400000000 && clock["hclk_hz"] == 200000000,
        "profile clock mismatch",
    )?;
    let mut counts = BTreeMap::new();
    let mut hits = vec![0; w.ops.len()];
    for x in &w.slots {
        if !x.skip {
            hits[x.id as usize] += 1;
        }
    }
    for (i, op) in w.ops.iter().enumerate() {
        if hits[i] > 0 {
            *counts.entry(&op.op).or_insert(0u64) += hits[i];
        }
    }
    let mut ans = json!({"counts":counts,"unpriced":w.unpriced,"ccr":seed_timing::architecture::reg(&w.head,0xe000ed14),"slots":w.slots.len(),"marks":w.marks,"irq":w.irq,"headerNs":w.header_ns,"decodeNs":parsed+start.elapsed().as_nanos() as u64,"schema":"seedbench.m31/v1"});
    let variants = q["variants"].as_array().ok_or("variants")?;
    ensure((1..=32).contains(&variants.len()), "variant count")?;
    for a in variants {
        let tag = a["tag"].as_str().ok_or("variant tag")?;
        ensure(
            tag.len() <= 64
                && !tag.is_empty()
                && tag != "hotspots"
                && tag != "error"
                && ans.get(tag).is_none(),
            "duplicate or reserved variant tag",
        )?;
        let n = u32::try_from(a["v"].as_u64().ok_or("variant")?)?;
        let warm = a["warm"].as_u64().unwrap_or(if audio { 0 } else { 2 }) as usize;
        ensure(
            warm <= 32 && matches!(n, 1..=10 | 12..=31),
            "variant/warmup",
        )?;
        let mut result = run(
            if n == 31 {
                a["controls"].as_u64().unwrap_or(V31)
            } else if n == 30 {
                a["controls"].as_u64().unwrap_or(ACTIVE)
            } else {
                0
            },
            &w,
            if n == 31 { 30 } else { n },
            a["mode"].as_u64().unwrap_or(0) as u32,
            warm,
            if audio { 0 } else { 16 },
            a["timeline"].as_u64().unwrap_or(0).min(256) as usize,
            audio,
            &a["seed"],
            &hits,
        )?;
        if matches!(n, 30 | 31) {
            ans["hotspots"] = result["hotspots"].take();
        }
        if let Some(obj) = result.as_object_mut() {
            obj.remove("hotspots");
        }
        ans[tag] = result;
    }
    Ok(ans)
}
// At most two complete windows live concurrently. A zero-capacity channel
// overlaps verified decoding with replay, preserving request order and stdout
// backpressure. A following request is never needed to flush the current one.
type Job = (Value, std::result::Result<(Window, u64), String>);
fn respond((q, job): Job) {
    let result = job.and_then(|(w, ns)| request(&q, w, ns).map_err(|e| e.to_string()));
    println!("{}", result.unwrap_or_else(|error| json!({"error":error})));
}
fn main() {
    let serial = std::env::args().any(|v| v == "--serial");
    let (tx, rx) = std::sync::mpsc::sync_channel::<Job>(0);
    let replay = (!serial).then(|| {
        std::thread::spawn(move || {
            for job in rx {
                respond(job)
            }
        })
    });
    for line in io::stdin()
        .lock()
        .lines()
        .map_while(std::result::Result::ok)
    {
        let q: Value = serde_json::from_str(&line).unwrap_or_default();
        let window = prepare(&q).map_err(|e| e.to_string());
        if serial {
            respond((q, window));
        } else if tx.send((q, window)).is_err() {
            break;
        }
    }
    drop(tx);
    if let Some(worker) = replay {
        worker.join().unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dirty_conflict() {
        let mut c = Cache::new(4);
        assert_eq!(c.touch(0, true, true), (true, false));
        assert_eq!(c.touch(31, false, true), (false, false));
        for n in 1..4 {
            c.touch(n * 4096, false, true);
        }
        assert_eq!(c.touch(16384, false, true), (true, true));
        assert!(!c.touch(4096, false, true).0);
    }
    #[test]
    fn list_dependencies() {
        assert_eq!(vector_mask(0x7a01ecf3, true).unwrap(), mask("s15"));
        assert_eq!(vector_mask(0x7a01ecec, false).unwrap(), mask("s15"));
        assert_eq!(
            vector_mask(0x8b04ecb0, true).unwrap(),
            mask("d8") | mask("d9")
        );
        assert!(vector_mask(0x7a01ecf3, false).is_err());
        assert!(vector_mask(0xfa02ecf0, true).is_err());
        assert!(vector_mask(0x8b03ecb0, true).is_err());
        assert!(vector_mask(0x7a00ecf3, true).is_err());
    }
    #[test]
    fn narrow_and_multiple() {
        let mut op = Op {
            code: 0x7a01ecf3,
            pc: 0x08000100,
            size: 4,
            op: "vldmia".into(),
            args: "r3!, {s15}".into(),
            kind: "multiple".into(),
            read: vec!["r3".into()],
            write: vec!["r3".into()],
        };
        let mut load = rule(&op, true, 30).unwrap();
        transfer(&mut load, &op, V31).unwrap();
        assert!(load.scalar_list && !load.vlist);
        assert_eq!(load.write, mask("r3") | mask("s15"));
        assert_eq!(load.addr, mask("r3"));
        op.op = "vstmia".into();
        op.args = "r3!, {s14, s15}".into();
        op.code = 0x7a02eca3;
        let mut store = rule(&op, true, 30).unwrap();
        transfer(&mut store, &op, V31).unwrap();
        assert!(!store.scalar_list && store.vlist && store.store);
        assert_eq!(store.read, mask("r3") | mask("s14") | mask("s15"));
    }
    #[test]
    fn alias() {
        assert_eq!(mask("d1"), mask("s2") | mask("s3"));
        assert_eq!(mask("ip"), mask("r12"))
    }
    #[test]
    fn invalid_trace() {
        assert!(prepare(&json!({})).is_err())
    }
    #[test]
    fn no_allocate() {
        let mut c = Cache::new(2);
        c.touch(0, true, false);
        assert!(c.touch(0, false, true).0);
    }
}
