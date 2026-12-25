use crate::{architecture::Profile, trace::Op};
use serde::Serialize;
use std::collections::BTreeMap;
#[derive(Default, Clone, Copy)]
struct Ready {
    tick: u64,
    producer: u64,
}
#[derive(Default, Serialize)]
pub struct Score {
    #[serde(skip)]
    ready: [[Ready; 32]; 2],
    #[serde(skip)]
    unit: [u64; 12],
    #[serde(skip)]
    issue: u64,
    #[serde(skip)]
    pair: Option<u32>,
    #[serde(skip)]
    predictor: BTreeMap<u32, u8>,
    pub branches_tested: u64,
    pub mispredictions: u64,
    pub failed_slots: u64,
    pub cycles: u64,
    pub dependency: u64,
    pub occupancy: u64,
    pub memory_wait: u64,
    pub data_demand: u64,
    pub pairs: u64,
    pub unknown: u64,
    pub redirects: u64,
    pub positions: u64,
    pub waits: BTreeMap<String, u64>,
    pub timeline: Vec<serde_json::Value>,
    #[serde(skip)]
    pub timeline_limit: Option<usize>,
}
pub fn index(r: &str) -> usize {
    match r {
        "sb" => 9,
        "sl" => 10,
        "fp" => 11,
        "ip" => 12,
        "sp" => 13,
        "lr" => 14,
        "pc" => 15,
        "cpsr" | "apsr" => 48,
        "fpscr" | "fpscr_nzcv" => 49,
        "itstate" => 50,
        _ => match r.as_bytes().first() {
            Some(b'r') => r[1..].parse::<usize>().unwrap_or(63).min(63),
            Some(b's') => 16 + r[1..].parse::<usize>().unwrap_or(31).min(31),
            _ => 63,
        },
    }
}
fn resource(u: &str) -> usize {
    match u {
        "alu" => 0,
        "alu2" => 1,
        "fp" => 2,
        "lsu" => 3,
        "mac" => 4,
        "div" => 5,
        "simd" => 6,
        "branch" => 7,
        _ => 8,
    }
}
pub fn rule(op: &Op, llvm: bool) -> Option<(&'static str, u64, u64)> {
    // (resource, producer-to-use prior, initiation interval scenario)
    let dp = op.op.contains("f64");
    let choose = |a, b| if llvm { b } else { a };
    Some(match op.kind.as_str() {
        "integer" | "logical" | "shift" => ("alu", choose(2, 1), 1),
        "saturate" | "simd" => ("simd", 2, 1),
        "multiply" | "mac" => ("mac", 2, 1),
        "divide" => ("div", choose(4, 7), choose(4, 7)),
        "load" | "multiple" | "stack" | "exclusive" => ("lsu", 2, 1),
        "store" => ("lsu", 0, 1),
        "float" => ("fp", if dp { choose(3, 4) } else { 3 }, 1),
        "fmul" => ("fp", if dp { choose(6, 7) } else { 3 }, 1),
        "fmac" => ("fp", if dp { choose(10, 11) } else { 6 }, 1),
        "divfp" | "sqrtfp" => {
            let n = if dp { choose(31, 30) } else { 16 };
            ("fp", n, n)
        }
        "selectfp" | "minmaxfp" | "comparefp" | "convert" => ("fp", 3, 1),
        "return" | "call" | "branch" => ("branch", choose(0, 2), 1),
        "barrier" | "system" | "predicate" => ("control", 0, 1),
        _ => return None,
    })
}
impl Score {
    pub fn fence(&mut self) {
        self.issue = self.cycles;
        self.pair = None;
    }
    pub fn branch(&mut self, pc: u32, taken: bool, p: &Profile) {
        self.branches_tested += 1;
        self.pair = None;
        let mut miss = taken;
        if p.predictor {
            let state = self.predictor.entry(pc).or_insert(1);
            miss = (*state >= 2) != taken;
            *state = if taken {
                (*state + 1).min(3)
            } else {
                state.saturating_sub(1)
            };
        }
        if miss {
            self.mispredictions += 1;
            let t = p.redirect_ticks.unwrap_or(0) as u64;
            self.issue += t;
            self.cycles = self.cycles.max(self.issue);
            self.redirects += t;
        }
    }
    pub fn skip(&mut self, p: &Profile, fetch: u64) {
        self.failed_slots += 1;
        self.positions += 1;
        self.pair = None;
        self.memory_wait += fetch;
        self.issue += fetch + u64::from(!p.suppress_failed_frontend);
        self.cycles = self.cycles.max(self.issue);
    }
    pub fn suppressed(&mut self, op: &Op, p: &Profile, fetch: u64) {
        self.skip(p, fetch);
        if self.timeline.len() < self.timeline_limit.unwrap_or(96) {
            self.timeline.push(serde_json::json!({"suppressed":true,"slot":self.positions,"pc":op.pc,"op":op.op,"args":op.args,"code":op.code,"size":op.size,"read":op.read,"write":op.write,"kind":op.kind,"unit":"suppressed","issue":self.issue-u64::from(!p.suppress_failed_frontend),"complete":self.issue,"release":self.issue,"dependency":"","source":0,"hazard":"","stall":0,"structural":0,"pair":false,"fetch":fetch,"data":0}));
        }
    }
    pub fn step(&mut self, op: &Op, p: &Profile, fetch: u64, data: u64) {
        self.issue_slot(op, p, fetch, data, 0, false)
    }
    pub fn issue_slot(
        &mut self,
        op: &Op,
        p: &Profile,
        fetch: u64,
        data: u64,
        beats: usize,
        it: bool,
    ) {
        self.positions += 1;
        let Some((mut unit, mut latency, mut interval)) = rule(op, p.prior == "llvm") else {
            self.unknown += 1;
            self.fence();
            return;
        };
        if p.slow_fp && unit == "fp" {
            latency += 1;
        }
        if op.kind == "barrier" {
            self.fence()
        }
        if unit == "lsu" && beats > 1 {
            interval = beats as u64;
            latency += interval - 1;
        }
        let simple = unit == "alu"
            && op.size == 2
            && !it
            && !op.write.iter().any(|x| x == "sp" || x == "cpsr")
            && op.read.len() <= 2;
        let pair = p.pair_simple && simple && self.pair == Some(op.pc / 8) && fetch == 0;
        let start = self.issue - u64::from(pair);
        let mut eligible = start + fetch;
        self.memory_wait += fetch;
        self.data_demand += data;
        let mut why = "";
        let mut prior = 0;
        let mut hazard = "";
        let suppress = it
            && op.size == 2
            && !op.op.starts_with("cmp")
            && !op.op.starts_with("cmn")
            && !op.op.starts_with("tst");
        for (dep, regs) in [("RAW", &op.read), ("WAW", &op.write)] {
            for r in regs {
                if suppress && dep == "WAW" && r == "cpsr" {
                    continue;
                }
                let i = index(r);
                let v = self.ready[i / 32][i % 32];
                if v.tick > eligible {
                    eligible = v.tick;
                    why = r;
                    prior = v.producer;
                    hazard = dep;
                }
            }
        }
        let paired = pair && eligible == start;
        if paired {
            unit = "alu2";
            self.pairs += 1
        }
        let stall = eligible.saturating_sub(self.issue + fetch);
        if stall > 0 {
            self.dependency += stall;
            if let Some(x) = self.waits.get_mut(why) {
                *x += stall
            } else {
                self.waits.insert(why.into(), stall);
            }
        }
        let id = resource(unit);
        let t = eligible.max(self.unit[id]);
        self.occupancy += t - eligible;
        let complete = t + latency + data;
        for r in &op.write {
            if suppress && r == "cpsr" {
                continue;
            }
            let i = index(r);
            self.ready[i / 32][i % 32] = Ready {
                tick: complete,
                producer: self.positions,
            };
        }
        self.unit[id] = t + interval + data;
        self.issue = t + 1;
        self.pair = if simple && !paired {
            Some(op.pc / 8)
        } else {
            None
        };
        self.cycles = self.cycles.max(complete).max(self.issue);
        if self.timeline.len() < self.timeline_limit.unwrap_or(96) {
            self.timeline.push(serde_json::json!({"suppressed":false,"slot":self.positions,"pc":op.pc,"op":op.op,"args":op.args,"code":op.code,"size":op.size,"read":op.read,"write":op.write,"kind":op.kind,"unit":unit,"issue":t,"complete":complete,"release":self.unit[id],"dependency":why,"source":prior,"hazard":hazard,"stall":stall,"structural":t-eligible,"pair":paired,"fetch":fetch,"data":data}));
        }
        if op.kind == "barrier" {
            self.fence()
        }
    }
}
