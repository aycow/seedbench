//! Thumb ITSTATE. Only trusted pre-IT flags can suppress a slot.
use crate::{ensure, trace::Op, Result};
use serde::Serialize;
pub fn holds(condition: u8, flags: u32) -> bool {
    let n = flags >> 31 != 0;
    let z = flags >> 30 & 1 != 0;
    let c = flags >> 29 & 1 != 0;
    let v = flags >> 28 & 1 != 0;
    let base = match condition >> 1 {
        0 => z,
        1 => c,
        2 => n,
        3 => v,
        4 => c && !z,
        5 => n == v,
        6 => !z && n == v,
        _ => true,
    };
    base ^ (condition & 1 != 0 && condition != 15)
}
#[derive(Default, Clone, Copy)]
struct Frame {
    state: u8,
    flags: Option<u32>,
}
#[derive(Default, Serialize)]
pub struct Predicates {
    #[serde(skip)]
    current: Frame,
    #[serde(skip)]
    saved: Vec<Frame>,
    #[serde(skip)]
    observations: Vec<[u32; 2]>,
    pub used: usize,
    pub passed: u64,
    pub failed: u64,
    pub unresolved: u64,
    pub interrupted: u64,
    pub examples: Vec<serde_json::Value>,
}
impl Predicates {
    pub fn new(h: &serde_json::Value) -> Result<Self> {
        let mut x = Self::default();
        if let Some(v) = h.get("predicates") {
            x.observations = serde_json::from_value(v.clone())?;
        }
        Ok(x)
    }
    pub fn finish(&self) -> Result<()> {
        ensure(
            self.used == self.observations.len(),
            "unused condition observations",
        )
    }
    pub fn gap(&mut self) {
        self.current = Frame::default();
        self.saved.clear();
    }
    pub fn entry(&mut self) {
        if self.current.state != 0 {
            self.interrupted += 1
        }
        self.saved.push(self.current);
        self.current = Frame::default();
    }
    pub fn exit(&mut self) {
        self.current = self.saved.pop().unwrap_or_default();
    }
    pub fn advance(&mut self, op: &Op) -> Result<(bool, bool)> {
        let f = &mut self.current;
        if op.kind == "predicate" {
            ensure(
                f.state == 0 && op.code & 0xff00 == 0xbf00 && op.code & 15 != 0,
                "invalid IT sequence",
            )?;
            f.state = op.code as u8;
            if !self.observations.is_empty() {
                let [pc, flags] = *self
                    .observations
                    .get(self.used)
                    .ok_or("missing predicate sample")?;
                ensure(pc == op.pc, "out-of-order IT flags")?;
                self.used += 1;
                f.flags = Some(flags);
            } else {
                f.flags = None
            }
            return Ok((false, false));
        }
        if f.state == 0 {
            return Ok((false, false));
        }
        let result = f.flags.map(|flags| holds(f.state >> 4, flags));
        match result {
            Some(true) => self.passed += 1,
            Some(false) => self.failed += 1,
            None => self.unresolved += 1,
        }
        if self.examples.len() < 32 {
            self.examples.push(
                serde_json::json!({"pc":op.pc,"itstate":f.state,"flags":f.flags,"passed":result}),
            );
        }
        f.state = if f.state & 7 == 0 {
            0
        } else {
            (f.state & 0xe0) | ((f.state << 1) & 31)
        };
        if result != Some(false)
            && op.write.iter().any(|r| r == "cpsr")
            && (op.size == 4
                || op.op.starts_with("cmp")
                || op.op.starts_with("tst")
                || op.op.starts_with("cmn"))
        {
            f.flags = None;
        }
        Ok((true, result == Some(false)))
    }
}
