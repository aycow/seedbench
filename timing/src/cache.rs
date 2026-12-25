use serde::Serialize;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

#[derive(Default, Serialize)]
pub struct Stats {
    pub conflict_candidates: u64,
    pub capacity_or_policy: u64,
    pub unique_lines: usize,
    pub dirty_invalidations: u64,
    pub hits: u64,
    pub misses: u64,
    pub compulsory: u64,
    pub revisits: u64,
    pub evictions: u64,
    pub fills: u64,
    pub writebacks: u64,
    pub bypass: u64,
    pub maintenance: u64,
    pub set_pressure: u64,
}
#[derive(Clone, Copy)]
struct Line {
    way: usize,
    addr: u32,
    dirty: bool,
}
pub struct Cache {
    pub stats: Stats,
    pub accesses: Vec<u64>,
    pub misses: Vec<u64>,
    pub evictions: Vec<u64>,
    pub writebacks: Vec<u64>,
    sets: Vec<VecDeque<Line>>,
    ways: usize,
    fifo: bool,
    seen: HashSet<u32>,
    order: BTreeSet<(u64, u32)>,
    shadow: HashMap<u32, u64>,
    tick: u64,
}
#[derive(Default)]
pub struct Access {
    pub fill: bool,
    pub victim: Option<u32>,
    pub forward: bool,
}
impl Cache {
    pub fn new(sets: usize, ways: usize, fifo: bool) -> Self {
        Self {
            stats: Stats::default(),
            accesses: vec![0; sets],
            misses: vec![0; sets],
            evictions: vec![0; sets],
            writebacks: vec![0; sets],
            sets: vec![VecDeque::new(); sets],
            ways,
            fifo,
            seen: HashSet::new(),
            order: BTreeSet::new(),
            shadow: HashMap::new(),
            tick: 0,
        }
    }
    pub fn line(&mut self, a: u32, write: bool, wb: bool, wa: bool) -> Access {
        let addr = a & !31;
        let idx = addr as usize / 32 % self.sets.len();
        self.accesses[idx] += 1;
        let full = self.shadow.contains_key(&addr);
        if full || !write || wa {
            self.tick += 1;
            if let Some(last) = self.shadow.insert(addr, self.tick) {
                self.order.remove(&(last, addr));
            }
            self.order.insert((self.tick, addr));
            if self.order.len() > self.ways * self.sets.len() {
                let (_, v) = self.order.pop_first().unwrap();
                self.shadow.remove(&v);
            }
        }
        let set = &mut self.sets[idx];
        let mut response = Access {
            forward: write && !wb,
            ..Access::default()
        };
        if let Some(n) = set.iter().position(|x| x.addr == addr) {
            self.stats.hits += 1;
            if write && wb {
                set[n].dirty = true
            }
            if !self.fifo {
                let x = set.remove(n).unwrap();
                set.push_back(x);
            }
        } else {
            self.stats.misses += 1;
            self.misses[idx] += 1;
            if self.seen.insert(addr) {
                self.stats.unique_lines += 1;
                self.stats.compulsory += 1
            } else {
                self.stats.revisits += 1;
                if full {
                    self.stats.conflict_candidates += 1
                } else {
                    self.stats.capacity_or_policy += 1
                }
                if set.len() == self.ways {
                    self.stats.set_pressure += 1;
                }
            }
            if write && !wa {
                response.forward = true;
                return response;
            }
            if set.len() == self.ways {
                let old = set.pop_front().unwrap();
                self.stats.evictions += 1;
                self.evictions[idx] += 1;
                if old.dirty {
                    self.stats.writebacks += 1;
                    self.writebacks[idx] += 1;
                    response.victim = Some(old.addr)
                }
            }
            self.stats.fills += 1;
            response.fill = true;
            let way = (0..self.ways)
                .find(|i| set.iter().all(|l| l.way != *i))
                .unwrap();
            set.push_back(Line {
                way,
                addr,
                dirty: write && wb,
            });
        }
        response
    }
    pub fn occupancy(&self) -> Vec<usize> {
        self.sets.iter().map(VecDeque::len).collect()
    }
    pub fn way(&mut self, v: u32, clean: bool, invalidate: bool) -> Vec<u32> {
        let set = (v as usize / 32) % self.sets.len();
        let way = (v >> (32 - self.ways.trailing_zeros())) as usize;
        let Some(line) = self.sets[set].iter().find(|l| l.way == way) else {
            self.stats.maintenance += 1;
            return vec![];
        };
        self.maintain(Some(line.addr), clean, invalidate)
    }
    pub fn contains(&self, a: u32) -> bool {
        self.sets[(a / 32) as usize % self.sets.len()]
            .iter()
            .any(|l| l.addr == a & !31)
    }
    pub fn maintain(&mut self, addr: Option<u32>, clean: bool, invalidate: bool) -> Vec<u32> {
        self.stats.maintenance += 1;
        if invalidate {
            if let Some(x) = addr {
                let a = x & !31;
                if let Some(prev) = self.shadow.remove(&a) {
                    self.order.remove(&(prev, a));
                }
            } else {
                self.order.clear();
                self.shadow.clear();
            }
        }
        let mut dirty = Vec::new();
        for set in &mut self.sets {
            set.retain_mut(|line| {
                if addr.is_some_and(|v| v & !31 != line.addr) {
                    return true;
                }
                if clean && line.dirty {
                    dirty.push(line.addr);
                    line.dirty = false
                }
                if line.dirty && invalidate {
                    self.stats.dirty_invalidations += 1;
                }
                !invalidate
            });
        }
        for addr in &dirty {
            self.writebacks[(*addr / 32) as usize % self.sets.len()] += 1;
        }
        self.stats.writebacks += dirty.len() as u64;
        dirty
    }
}
