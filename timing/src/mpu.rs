//! ARMv7-M PMSAv7 decode. Profiles assume privileged CPU accesses.
use serde::Serialize;
#[derive(Default, Serialize, Clone)]
pub struct Mpu {
    pub ctrl: u32,
    pub rnr: u32,
    pub regions: [(u32, u32); 16],
    pub writes: u32,
    pub invalid: u32,
}
#[derive(Serialize, Copy, Clone, Debug, PartialEq)]
pub struct Attributes {
    pub number: u32,
    pub tex: u32,
    pub c: bool,
    pub b: bool,
    pub shareable: bool,
    pub ap: u32,
    pub xn: bool,
    pub normal: bool,
    pub cacheable: bool,
    pub wb: bool,
    pub allocate: bool,
    pub reserved: bool,
}
impl Mpu {
    pub fn write(&mut self, addr: u32, v: u32) {
        self.writes += 1;
        match addr {
            0xe000ed94 => self.ctrl = v,
            0xe000ed98 => self.rnr = v & 255,
            0xe000ed9c..=0xe000edb8 => {
                let alias = (addr - 0xe000ed9c) / 8;
                let mut i = if alias == 0 {
                    self.rnr
                } else {
                    (self.rnr & !3) | alias
                };
                let base = (addr - 0xe000ed9c) % 8 == 0;
                if base && v & 16 != 0 {
                    i = v & 15;
                    self.rnr = i
                }
                if i >= 16 {
                    self.invalid += 1;
                    return;
                }
                if base {
                    self.regions[i as usize].0 = v & !31
                } else {
                    self.regions[i as usize].1 = v
                }
            }
            _ => self.invalid += 1,
        }
    }
    pub fn resolve(&self, a: u32) -> Option<Attributes> {
        if self.ctrl & 1 == 0 {
            return None;
        }
        for (n, &(base, r)) in self.regions.iter().enumerate().rev() {
            let pow = ((r >> 1) & 31) + 1;
            if r & 1 == 0 || pow < 5 {
                continue;
            }
            let len = 1u64 << pow;
            if a as u64 / len != base as u64 / len {
                continue;
            }
            if pow >= 8 && r & (1 << (8 + ((a as u64 % len) / (len / 8)))) != 0 {
                continue;
            }
            let tex = r >> 19 & 7;
            let c = r & (1 << 17) != 0;
            let b = r & (1 << 16) != 0;
            let cb = (r >> 16) & 3;
            let shareable = r & (1 << 18) != 0;
            let normal = matches!((tex, cb), (0, 2 | 3) | (1, 0 | 3) | (4..=7, _));
            let reserved = !normal && !matches!((tex, cb), (0, 0 | 1) | (2, 0));
            let policy = if tex >= 4 {
                cb
            } else if tex == 1 && cb == 3 {
                1
            } else {
                cb
            };
            return Some(Attributes {
                number: n as u32,
                tex,
                c,
                b,
                shareable,
                ap: r >> 24 & 7,
                xn: r & (1 << 28) != 0,
                normal,
                cacheable: normal && policy != 0 && !shareable,
                wb: policy == 1 || policy == 3,
                allocate: policy == 1,
                reserved,
            });
        }
        None
    }
}
