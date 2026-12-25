//! Evidence contracts. Unknown service time is never a measured duration.
use crate::{
    ensure,
    trace::{Event, Op},
    Result,
};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct TransferDigest {
    sha: Sha256,
    count: u64,
    previous: [Option<u32>; 8],
}
impl TransferDigest {
    /// Includes post-reload NDTR. Order and all fields are bound by one streaming digest.
    pub fn record(
        &mut self,
        stream: u32,
        initial: u32,
        len: u32,
        remaining: u32,
        cr: u32,
        mem: u32,
        par: u32,
        w: u32,
    ) -> Result<()> {
        let circular = cr & 256 != 0;
        let tx = cr & 64 != 0;
        let prev = self.previous[stream as usize].unwrap_or(initial);
        ensure(
            prev > 0 && prev <= len && len <= 65535,
            "DMA invalid pre-transfer NDTR",
        )?;
        let complete = prev == 1;
        let wrap = complete && circular;
        let half = prev - 1 == len / 2;
        ensure(
            remaining == if wrap { len } else { prev - 1 },
            "DMA residual discontinuity",
        )?;
        let (src, dst) = if tx { (mem, par) } else { (par, mem) };
        for v in [
            stream,
            src,
            dst,
            w,
            u32::from(tx),
            len - prev,
            u32::from(circular),
            u32::from(wrap),
            u32::from(half),
            u32::from(complete),
            remaining,
        ] {
            self.sha.update(v.to_le_bytes());
        }
        self.previous[stream as usize] = Some(remaining);
        self.count += 1;
        Ok(())
    }
    pub fn finish(self) -> Value {
        json!({"transactions":self.count,"sha256":format!("{:x}",self.sha.finalize()),
            "category":"derived","format":"11 x u32 LE, stream src dst bytes tx index circular wrap half complete ndtr"})
    }
}

#[derive(Serialize, Default)]
pub struct Validation {
    pub required: u64,
    pub confirmed: u64,
    pub predicate_passed: u64,
    pub predicate_failed: u64,
    pub unresolved: u64,
    pub exclusive_no_store: u64,
    pub exclusive_compare_reads: u64,
    pub missing: u64,
    pub partial_beats: u64,
    pub fault_boundary: u64,
    pub interrupt_boundary: u64,
    pub capture_boundary: u64,
    pub diagnostics: Vec<Value>,
    #[serde(skip)]
    pending: Option<(u32, u32, u32)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Effect {
    Unconditional,
    Passed,
    Failed,
    Unresolved,
}

fn memory_bytes(op: &Op) -> Option<(bool, u32)> {
    let m = op.op.split('.').next()?;
    let list = matches!(op.kind.as_str(), "stack" | "multiple")
        || m.starts_with("pop")
        || m.starts_with("ldm");
    let write = m.starts_with("st") || m.starts_with("vst") || matches!(m, "push" | "vpush");
    if list {
        // Capstone's expanded register list includes implicit PC in pop {.., pc}.
        let bytes = op
            .args
            .split_once('{')
            .and_then(|(_, s)| s.split_once('}'))
            .map(|(s, _)| {
                s.split(',')
                    .map(|reg| if reg.trim().starts_with('d') { 8 } else { 4 })
                    .sum::<u32>()
            })
            .unwrap_or(4);
        return Some((write, bytes));
    }
    if !matches!(op.kind.as_str(), "load" | "store" | "exclusive")
        && !(m.starts_with("ldr") || matches!(m, "tbb" | "tbh"))
    {
        return None;
    }
    if m == "clrex" {
        return None;
    }
    let bytes = match m {
        "ldrb" | "ldrsb" | "strb" | "ldrexb" | "strexb" | "ldrbt" | "ldrsbt" | "strbt" | "tbb" => 1,
        "ldrh" | "ldrsh" | "strh" | "ldrexh" | "strexh" | "ldrht" | "ldrsht" | "strht" | "tbh" => 2,
        "ldrd" | "strd" | "ldrexd" | "strexd" => 8,
        "vldr" | "vstr" if op.args.starts_with('d') => 8,
        _ => 4,
    };
    Some((write, bytes))
}
impl Validation {
    pub fn invalid(&self) -> bool {
        self.missing + self.fault_boundary + self.interrupt_boundary + self.capture_boundary > 0
    }
    pub fn boundary(&mut self, kind: &str) {
        if let Some((pc, expected, seen)) = self.pending.take() {
            match kind {
                "fault" => self.fault_boundary += 1,
                "interrupt" => self.interrupt_boundary += 1,
                "capture" => self.capture_boundary += 1,
                _ => self.missing += 1,
            }
            if self.diagnostics.len() < 32 {
                self.diagnostics.push(
                    json!({"pc":pc,"expected_bytes":expected,"observed_bytes":seen,"context":kind}),
                )
            }
        }
    }
    pub fn check(&mut self, op: &Op, condition: Effect, events: &[Event]) -> Result<()> {
        self.boundary("missing");
        let Some((store, expected)) = memory_bytes(op) else {
            ensure(
                !op.op.starts_with("clrex") || events.is_empty(),
                "unexpected CLREX memory effect",
            )?;
            return Ok(());
        };
        match condition {
            Effect::Failed => {
                self.predicate_failed += 1;
                return ensure(events.is_empty(), "predicate-failed memory effect");
            }
            Effect::Unresolved => self.unresolved += 1,
            Effect::Passed => self.predicate_passed += 1,
            _ => (),
        }
        // Renode may observe a compare read at STREX before committing a write.
        // Retain it as simulator traffic, without counting it as the required store.
        let mut events = events;
        if op.op.starts_with("strex") && events.first().is_some_and(|e| e.0 & 1 == 0) {
            ensure(
                events[0].3 == expected && events.get(1).is_none_or(|e| e.2 == events[0].2),
                "exclusive comparison mismatch",
            )?;
            self.exclusive_compare_reads += 1;
            events = &events[1..];
        }
        let mut seen = 0u32;
        for Event(t, _, _, width, _) in events {
            ensure((*t & 1 != 0) == store, "memory direction mismatch")?;
            seen = seen.checked_add(*width).ok_or("memory size overflow")?;
        }
        ensure(seen <= expected, "unexpected extra memory bytes")?;
        if condition == Effect::Unresolved && seen == 0 {
            return Ok(());
        }
        if op.op.starts_with("strex") && seen == 0 {
            // The status register is not recorded. Do not infer a missing store or a proven failure.
            self.exclusive_no_store += 1;
            return Ok(());
        }
        self.required += 1;
        if seen == expected {
            self.confirmed += 1
        } else {
            self.partial_beats += u64::from(seen != 0);
            self.pending = Some((op.pc, expected, seen))
        }
        Ok(())
    }
}

#[derive(Default, Serialize)]
pub struct DevicePath {
    pub unknown: u64,
    pub bytes: u64,
    pub writes: u64,
    pub minimum_bus_ticks: u64,
    pub minimum_unavailable: u64,
    pub scenario_ticks: Option<u64>,
    pub response_ticks: Option<u64>,
    pub basis: &'static str,
    pub in_callback: u64,
}
#[derive(Default, Serialize)]
pub struct DeviceService {
    pub total_unknown: u64,
    pub cpu_unknown: u64,
    pub dma_unknown: u64,
    pub callback_cpu_unknown: u64,
    pub callback_dma_unknown: u64,
    pub outside_callback_unknown: u64,
    pub minimum_bus_ticks: u64,
    pub possible_overlap: bool,
    pub by_path: BTreeMap<String, DevicePath>,
    #[serde(skip)]
    pub callback: bool,
}
impl DeviceService {
    pub fn charge(
        &mut self,
        master: &str,
        addr: u32,
        bytes: u64,
        write: bool,
        beats: u64,
        core: u64,
        hclk: u64,
        pclk2: Option<u64>,
    ) -> Option<u64> {
        // RM0433 memory map. Nominal bus occupancy in a no-wait scenario only.
        let (path, min) = match addr {
            0x40015800..=0x40015bff => (
                "APB2/SAI1",
                pclk2
                    .filter(|x| *x > 0)
                    .map(|hz| (2 * beats * core).div_ceil(hz)),
            ),
            0x40020000..=0x40020bff => (
                "AHB1/DMA",
                (hclk > 0).then(|| (beats * core).div_ceil(hclk)),
            ),
            0x40022000..=0x400223ff => (
                "AHB1/ADC12",
                (hclk > 0).then(|| (beats * core).div_ceil(hclk)),
            ),
            0x40000000..=0x5fffffff => ("MMIO/unpriced", None),
            0xe0000000..=0xe000ffff => ("PPB/assumed", None),
            _ => ("Other/unpriced", None),
        };
        let a = self.by_path.entry(format!("{master}/{path}")).or_default();
        a.unknown += 1;
        a.basis = match (path, min) {
            ("APB2/SAI1", Some(_)) => "APB setup and access phases without waits",
            (_, Some(_)) => "AHB pipelined data beat without waits",
            ("PPB/assumed", _) => "assumed one core tick per beat",
            _ => "unpriced",
        };
        if let Some(t) = min.or_else(|| (path == "PPB/assumed").then_some(beats)) {
            *a.scenario_ticks.get_or_insert(0) += t;
        }
        a.bytes += bytes;
        a.writes += u64::from(write);
        a.in_callback += u64::from(self.callback);
        self.total_unknown += 1;
        if master == "DMA1" {
            self.dma_unknown += 1;
            self.callback_dma_unknown += u64::from(self.callback);
        } else {
            self.cpu_unknown += 1;
            self.callback_cpu_unknown += u64::from(self.callback);
        }
        self.outside_callback_unknown += u64::from(!self.callback);
        self.possible_overlap = self.dma_unknown > 0;
        if let Some(t) = min {
            a.minimum_bus_ticks += t;
            self.minimum_bus_ticks += t
        } else {
            a.minimum_unavailable += 1
        }
        min
    }
}

#[derive(Default)]
pub struct Activity {
    pub slots: u64,
    pub callback_slots: u64,
    pub focus_slots: u64,
    pub calls: u64,
    pub bytes: u64,
    pub ticks: u64,
    pub i: u64,
    pub d: u64,
}
impl Activity {
    pub fn append(&mut self, x: &Self) {
        self.slots += x.slots;
        self.callback_slots += x.callback_slots;
        self.focus_slots += x.focus_slots;
        self.calls += x.calls;
        self.bytes += x.bytes;
        self.ticks += x.ticks;
        self.i += x.i;
        self.d += x.d;
    }
}

pub fn eligibility(r: &Value) -> Value {
    let mut cost = vec![];
    let mut trace = vec![];
    let mut memory = vec![];
    let mut slots = vec![];
    let reason = |code: &str, message: &str| json!({"code":code,"message":message});
    let item = |category: &str, available: bool, conditional: bool, reasons: &[Value]| {
        json!({
        "category":category,"available":available,"conditional":conditional,"reasons":reasons})
    };
    let c = &r["coverage"];
    let measured = c["data"] == true;
    let mut complete = c["signals"] == true && measured;
    if c["signals"] != true {
        trace.push(reason(
            "no_dma",
            "DMAMUX and SAI assertions were not recorded.",
        ));
    }
    if !measured {
        memory.push(reason("no_data", "No CPU data events in this mode."))
    }
    if c["filtered"] == true {
        slots.push(reason(
            "filtered",
            "Slot totals include gaps. Detailed timing is disabled.",
        ));
        memory.push(reason(
            "filtered",
            "Only selected block prefixes have data events.",
        ));
        complete = false;
    }
    if r["trace"]["reason"] != "duration" {
        trace.push(reason(
            "prefix",
            "Only a prefix was captured. Endpoint state and audio include the full run.",
        ));
        complete = false;
    }
    if r["predicates"]["unresolved"].as_u64().unwrap_or(0) > 0 {
        slots.push(reason(
            "predicate_unknown",
            "Some counted Thumb slots may have been suppressed. Replay assumes they ran.",
        ));
        complete = false;
    }
    if r["memory_validation"]["unresolved"].as_u64().unwrap_or(0) > 0 {
        memory.push(reason(
            "guard_unresolved",
            "Guard outcomes are unavailable for some data operations.",
        ));
    }
    if r["memory_validation"]["exclusive_no_store"]
        .as_u64()
        .unwrap_or(0)
        > 0
    {
        memory.push(reason("exclusive_unknown","A store-exclusive with no write can reflect a failed reservation. Status registers were not sampled."));
        complete = false;
    }
    if r["memory_validation"]["incomplete"] == true {
        memory.push(reason(
            "memory_incomplete",
            "Required data events are absent or partial. Memory-aware timing withheld.",
        ));
        complete = false;
    }
    if c["ambiguous_memory"].as_u64().unwrap_or(0) > 0
        || c["unresolved_edges"].as_u64().unwrap_or(0) > 0
    {
        trace.push(reason(
            "ambiguous_path",
            "Some data or control-flow events cannot be bound.",
        ));
        complete = false;
    }
    if c["constant_configuration"] != true {
        trace.push(reason(
            "changed_configuration",
            "Configuration changed during capture. A constant-clock estimate is unavailable.",
        ));
        complete = false;
    }
    if r["dma"]["unknown_addresses"].as_u64().unwrap_or(0) > 0 {
        memory.push(reason(
            "dma_unknown",
            "Unsupported DMA configuration prevents endpoint reconstruction.",
        ));
        complete = false;
    }
    if r["interrupts"]["unmatched"].as_u64().unwrap_or(0) > 0
        || r["callback"]["partial"].as_u64().unwrap_or(0) > 0
    {
        trace.push(reason(
            "partial_context",
            "Capture has unfinished or unmatched handler or callback spans.",
        ));
        complete = false;
    }
    if r["cost_gaps"].as_u64().unwrap_or(0) > 0
        || c["unsupported"].as_object().is_some_and(|v| !v.is_empty())
    {
        cost.push(reason(
            "unknown_operation",
            "At least one operation lacks a cost rule. Timing withheld.",
        ));
    }
    if r["level"].as_u64().unwrap_or(0) < 2 {
        cost.push(reason(
            "counts_only",
            "No issue schedule at this analysis level.",
        ));
    } else if r["level"] == 2 {
        cost.push(reason(
            "pipeline_only",
            "This estimate excludes memory and bus service.",
        ));
    }
    if r["device_service"]["total_unknown"].as_u64().unwrap_or(0) > 0 {
        cost.push(reason("device_response_unknown","Only supported transfer demand is scheduled. Device response, wait states, and downstream delays are unknown."));
    }
    if r["callback"]["possible_divergence"] == true {
        cost.push(reason(
            "fixed_path",
            "Peripheral reads and interrupt order may change under another schedule.",
        ));
    }
    if r["configuration"]["cycle_budget"].is_null() {
        cost.push(reason(
            "budget_unknown",
            "A stable clock and supported block budget were not established.",
        ));
    }
    if r["callback"]["argument_conflicts"].as_u64().unwrap_or(0) > 0 {
        cost.push(reason(
            "frame_mismatch",
            "The callback argument disagrees with the derived block size.",
        ));
    }
    if r["callback"]["samples"]
        .as_array()
        .is_none_or(|v| v.is_empty())
    {
        cost.push(reason(
            "no_callbacks",
            "No complete callback spans were identified.",
        ));
    }
    trace.extend_from_slice(&slots);
    trace.extend_from_slice(&memory);
    cost.extend_from_slice(&trace);
    let has_cost = if r["level"] == 3 {
        !r["with_memory"].is_null()
    } else {
        !r["pipeline"].is_null()
    };
    let sens = if has_cost {
        vec![reason(
            "run_sensitivity",
            "Use matched replays to evaluate sensitivity. No physical confidence interval.",
        )]
    } else {
        cost.clone()
    };
    json!({
        "instructions":item("observed",true,!slots.is_empty(),&slots),
        "memory":item(if measured{"observed"}else{"unavailable"},measured,!memory.is_empty(),&memory),
        "cost":item(if has_cost{"modeled"}else{"unavailable"},has_cost,has_cost,&cost),
        "utilization":item(if r["callback"]["mean_utilization"].is_number(){"modeled"}else{"unavailable"},
            r["callback"]["mean_utilization"].is_number(),r["callback"]["mean_utilization"].is_number(),&cost),
        "sensitivity":item("unavailable",false,false,&sens),
        "assumptions":item("assumed",true,true,&[reason("uncalibrated","Profile timing constants and initial cache state are unverified scenarios.")]),
        "budget":item(if r["configuration"]["cycle_budget"].is_number(){"derived"}else{"unavailable"},
            r["configuration"]["cycle_budget"].is_number() && c["constant_configuration"]==true,true,&cost),
        "trace":item("derived",complete,false,&trace),
        "hardware":item("unsupported",false,false,&[reason("no_physical_validation","No independent hardware measurement provenance. No safe or unsafe conclusion.")])
    })
}
