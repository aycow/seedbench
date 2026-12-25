use crate::{
    architecture::{reg, Profile},
    cache::Cache,
};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
pub fn region(a: u32) -> &'static str {
    match a {
        0..=0xffff => "ITCM",
        0x08000000..=0x0801ffff => "Flash",
        0x20000000..=0x2001ffff => "DTCM",
        0x24000000..=0x2407ffff => "AXI",
        0x30000000..=0x3001ffff => "SRAM1",
        0x30020000..=0x3003ffff => "SRAM2",
        0x30040000..=0x30047fff => "SRAM3",
        0x38000000..=0x3800ffff => "SRAM4",
        0x38800000..=0x38800fff => "Backup",
        0xc0000000..=0xc3ffffff => "SDRAM",
        0x90000000..=0x907fffff => "QSPI",
        0x40000000..=0x5fffffff => "MMIO",
        0xe0000000..=0xe000ffff => "PPB",
        _ => "Other",
    }
}
pub fn attributes(a: u32, p: &Profile) -> (bool, bool, bool) {
    let lib = p.mpu == "libDaisy-v8-assumed";
    match region(a) {
        "Flash" | "QSPI" => (true, false, false),
        "SDRAM" if lib => (true, true, false),
        "Backup" if lib => (false, false, false),
        "SRAM1" if lib && a < 0x30008000 => (false, false, false),
        "AXI" | "SRAM1" | "SRAM2" | "SRAM3" | "SRAM4" | "Backup" => (true, true, true),
        _ => (false, false, false),
    }
}
#[derive(Serialize, Default)]
pub struct Traffic {
    pub reads: u64,
    pub writes: u64,
    pub bytes: u64,
    pub aligned_fault_risk: u64,
    pub sequential: u64,
    pub repeated: u64,
    pub widths: BTreeMap<u32, u64>,
    pub start: Option<u32>,
    pub last_byte: u32,
    #[serde(skip)]
    prev: Option<(u32, u32)>,
}
impl Traffic {
    pub fn see(&mut self, a: u32, w: u32, write: bool) {
        if write {
            self.writes += 1
        } else {
            self.reads += 1
        }
        self.bytes += w as u64;
        self.aligned_fault_risk += u64::from(a % w != 0);
        *self.widths.entry(w).or_default() += 1;
        if let Some((x, n)) = self.prev {
            self.sequential += u64::from(x.checked_add(n) == Some(a));
            self.repeated += u64::from(x == a);
        }
        self.prev = Some((a, w));
        self.start = Some(self.start.unwrap_or(a).min(a));
        self.last_byte = self.last_byte.max(a.saturating_add(w - 1));
    }
}
#[derive(Serialize, Default)]
pub struct PathStats {
    pub requests: u64,
    pub bytes: u64,
    pub beats: u64,
    pub port_bits: u64,
    pub ceiling_bytes_s: Option<u64>,
    pub service: u64,
    pub dma_delays: u64,
    pub unpriced_responses: u64,
}
#[derive(Default, Serialize)]
pub struct External {
    pub hits: u64,
    pub closed: u64,
    pub conflicts: u64,
    pub refreshes: u64,
    pub changes: u64,
    pub bursts: u64,
    pub recovery: u64,
    #[serde(skip)]
    activated: [Option<u64>; 4],
    #[serde(skip)]
    written: [Option<u64>; 4],
    #[serde(skip)]
    rows: [Option<u32>; 4],
    #[serde(skip)]
    last_write: Option<bool>,
    #[serde(skip)]
    last_refresh: u64,
}
pub struct Memory<'a> {
    pub i: Cache,
    pub d: Cache,
    pub paths: BTreeMap<String, PathStats>,
    pub external: External,
    pub coherence: u64,
    pub partial_maintenance: u64,
    pub unsupported: u64,
    pub device: crate::integrity::DeviceService,
    pclk2: Option<u64>,
    pub i_on: bool,
    pub d_on: bool,
    p: &'a Profile,
    core: u64,
    hclk: u64,
    ws: u64,
    qdiv: u64,
    sdtr: u64,
    refresh: u64,
    pub fabric: crate::bus::Fabric,
    pub mpu: crate::mpu::Mpu,
    pub fetch_reuse: u64,
    pub attribute_risks: u64,
    fetch_base: Option<u32>,
}
impl<'a> Memory<'a> {
    pub fn new(p: &'a Profile, h: &Value, c: &Value) -> Self {
        let fifo = p.replacement == "fifo";
        let enabled = |k: &str| {
            matches!(p.cache.as_str(), "cold" | "requested")
                || p.cache == "i-only" && k == "ccr_ic"
                || p.cache == "d-only" && k == "ccr_dc"
                || p.cache == "observed" && c[k] == 1
        };
        Self {
            i: Cache::new(256, 2, fifo),
            d: Cache::new(128, 4, fifo),
            paths: BTreeMap::new(),
            external: External::default(),
            coherence: 0,
            partial_maintenance: 0,
            unsupported: 0,
            device: Default::default(),
            pclk2: c["apb_hz"][1].as_u64(),
            i_on: enabled("ccr_ic"),
            d_on: enabled("ccr_dc"),
            p,
            core: c["core_hz"].as_u64().unwrap(),
            hclk: c["hclk_hz"].as_u64().unwrap(),
            ws: reg(h, 0x52002000) & 15,
            qdiv: c["qspi_div"].as_u64().unwrap(),
            sdtr: reg(h, 0x52004148),
            refresh: c["refresh_count"].as_u64().unwrap(),
            fabric: Default::default(),
            mpu: Default::default(),
            fetch_base: None,
            fetch_reuse: 0,
            attribute_risks: 0,
        }
    }
    fn sdram(&mut self, a: u32, bytes: u64, write: bool, at: u64) -> u64 {
        let e = &mut self.external;
        let rate = self.p.sdclk_hz;
        let mut ticks = bytes.div_ceil(4);
        e.bursts += if write {
            ticks
        } else {
            (ticks + (a as u64 / 4) % 4).div_ceil(4)
        };
        let now = at.saturating_mul(rate) / self.core;
        let period = match self.p.refresh.as_str() {
            "device" => rate * 64 / 8192000,
            "counter" => self.refresh + 1,
            _ => 0,
        };
        if period > 1 {
            let epoch = now / period;
            if epoch > e.last_refresh {
                e.rows = [None; 4];
                e.refreshes += 1;
                e.last_refresh = epoch;
                ticks += (80 * rate).div_ceil(1000000000);
            }
        }
        let bank = (a >> 24 & 3) as usize;
        let row = (a >> 11) & 8191;
        let min = (18 * rate).div_ceil(1000000000);
        let delay = |shift: u32| {
            if self.p.sdram == "device-minima" {
                min
            } else {
                min.max(((self.sdtr >> shift) & 15) + 1)
            }
        };
        if e.rows[bank] != Some(row) {
            let mut wait = 0;
            if e.rows[bank].is_some() {
                if let Some(start) = e.activated[bank] {
                    wait = wait.max((start + (48 * rate).div_ceil(1000000000)).saturating_sub(now));
                }
                if let Some(last) = e.written[bank] {
                    wait = wait.max((last + (15 * rate).div_ceil(1000000000)).saturating_sub(now));
                }
            }
            if let Some(last) = e.activated[bank] {
                wait = wait.max(
                    (last + (60 * rate).div_ceil(1000000000))
                        .saturating_sub(now + if e.rows[bank].is_some() { delay(20) } else { 0 }),
                );
            }
            e.recovery += wait;
            ticks += wait;
            e.activated[bank] =
                Some(now + wait + if e.rows[bank].is_some() { delay(20) } else { 0 });
        }
        match e.rows[bank] {
            Some(x) if x == row => e.hits += 1,
            Some(_) => {
                ticks += delay(20) + delay(24);
                e.conflicts += 1
            }
            None => {
                ticks += delay(24);
                e.closed += 1
            }
        }
        e.rows[bank] = Some(row);
        if !write {
            ticks += 3
        }
        if e.last_write.is_some_and(|x| x != write) {
            e.changes += 1
        }
        if write {
            e.written[bank] = Some(now + ticks);
        }
        if self.p.closed_rows {
            ticks += delay(20)
                + if write {
                    (15 * rate).div_ceil(1000000000)
                } else {
                    0
                };
            e.rows[bank] = None;
        }
        e.last_write = Some(write);
        (ticks * self.core).div_ceil(rate)
    }
    pub fn bus(&mut self, master: &str, a: u32, w: u32, write: bool, at: u64) -> u64 {
        let r = region(a);
        let dma = master == "DMA1";
        let width = if dma {
            4
        } else {
            match r {
                "AXI" | "Flash" | "ITCM" => 8,
                "QSPI" => 1,
                _ => 4,
            }
        };
        let bytes = w as u64;
        let beats = (bytes + (a as u64 % width)).div_ceil(width);
        let hz = match r {
            "DTCM" | "ITCM" | "PPB" => self.core,
            "SDRAM" => self.p.sdclk_hz,
            "QSPI" => (self.hclk / self.qdiv).max(1),
            _ => self.hclk,
        };
        let mut service = match r {
            "SDRAM" => self.sdram(a, bytes, write, at),
            "QSPI" => ((bytes * 2 + if self.p.qspi == "EB-first" { 22 } else { 14 }) * self.core)
                .div_ceil(hz),
            "Flash" => ((beats + self.ws) * self.core).div_ceil(hz),
            "MMIO" | "Other" | "PPB" => {
                self.unsupported += 1;
                let floor = self.device.charge(
                    master, a, bytes, write, beats, self.core, self.hclk, self.pclk2,
                );
                // Absent service durations are retained as exclusions. The scheduling
                // scenario advances only by transfer demand that can be represented.
                floor.unwrap_or(if r == "PPB" { beats } else { 0 })
            }
            _ => (beats * self.core).div_ceil(hz),
        };
        let entry = self.paths.entry(format!("{master}/{r}")).or_default();
        entry.requests += 1;
        if matches!(r, "MMIO" | "Other" | "PPB") {
            entry.unpriced_responses += 1;
        }
        entry.bytes += bytes;
        entry.beats += if r == "QSPI" { bytes * 2 } else { beats };
        entry.port_bits = if r == "QSPI" { 4 } else { width * 8 };
        entry.ceiling_bytes_s =
            (!matches!(r, "MMIO" | "Other")).then_some(hz * entry.port_bits / 8);
        let wait = self.fabric.transfer(
            &self.p.bus,
            master,
            r,
            a,
            bytes,
            entry.port_bits,
            write,
            at,
            service,
        );
        entry.dma_delays += if self.p.bus == "dma-first" { wait } else { 0 };
        service += wait;
        entry.service += service;
        service
    }
    pub fn access(&mut self, a: u32, w: u32, write: bool, fetch: bool, at: u64) -> u64 {
        let owner = if fetch { "I" } else { "D" };
        let mut cost = 0;
        let mut done = 0;
        while done < w {
            let x = a + done;
            let mut n = (32 - x % 32).min(w - done);
            let group = self.p.fetch_bytes;
            if fetch && group > 0 {
                n = n.min(group - x % group);
            }
            done += n;
            let (mut cached, mut wb, mut wa) = attributes(x, self.p);
            if let Some(attr) = self.mpu.resolve(x) {
                if attr.xn && fetch || attr.reserved || attr.ap == 0 || (write && attr.ap >= 5) {
                    self.attribute_risks += 1;
                }
                if !matches!(region(x), "ITCM" | "DTCM" | "PPB" | "MMIO") {
                    cached = attr.cacheable;
                    wb = attr.wb;
                    wa = attr.allocate;
                }
            }
            let cache = if fetch { &mut self.i } else { &mut self.d };
            if cached && (if fetch { self.i_on } else { self.d_on }) {
                let response = cache.line(x, write, wb, wa);
                if let Some(v) = response.victim {
                    cost += self.bus("WB", v, 32, true, at + cost)
                }
                if response.fill {
                    let fill = self.bus(owner, x & !31, 32, false, at + cost);
                    cost += if self.p.critical_word && matches!(region(x), "AXI" | "Flash") {
                        fill.saturating_sub((3 * self.core).div_ceil(self.hclk))
                    } else {
                        fill
                    }
                }
                if response.forward {
                    cost += self.bus(owner, x, n, true, at + cost)
                }
            } else {
                cache.stats.bypass += 1;
                if fetch && group > 0 {
                    let base = x & !(group - 1);
                    if self.fetch_base == Some(base) {
                        self.fetch_reuse += 1
                    } else {
                        cost += self.bus(owner, base, group, false, at + cost);
                        self.fetch_base = Some(base);
                    }
                } else {
                    cost += self.bus(owner, x, n, write, at + cost);
                }
            }
        }
        cost
    }
    pub fn maintenance(&mut self, a: u32, v: u32, at: u64) -> u64 {
        if matches!(a, 0xe000ef50 | 0xe000ef58 | 0xe000ed14) {
            self.fetch_base = None
        }
        let dirty = match a {
            0xe000ed14 => {
                if self.p.cache == "observed" {
                    self.i_on = v & (1 << 17) != 0;
                    self.d_on = v & (1 << 16) != 0;
                }
                return 0;
            }
            0xe000ef50 => self.i.maintain(None, false, true),
            0xe000ef58 => self.i.maintain(Some(v), false, true),
            0xe000ef5c => self.d.maintain(Some(v), false, true),
            0xe000ef64 | 0xe000ef68 => self.d.maintain(Some(v), true, false),
            0xe000ef70 => self.d.maintain(Some(v), true, true),
            0xe000ef60 => self.d.way(v, false, true),
            0xe000ef6c => self.d.way(v, true, false),
            0xe000ef74 => self.d.way(v, true, true),
            0xe000ed94..=0xe000edb8 => {
                self.mpu.write(a, v);
                return 0;
            }
            _ => return 0,
        };
        dirty
            .into_iter()
            .map(|x| self.bus("WB", x, 32, true, at))
            .sum()
    }
}
