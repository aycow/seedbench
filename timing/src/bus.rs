//! Conditional transaction order only. Never feeds the machine clock.
use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};
#[derive(Default, Serialize)]
pub struct Link {
    pub demand: u64,
    pub transactions: u64,
    pub bytes: u64,
    pub wait: u64,
    pub max_depth: usize,
    pub last_completion: u64,
    pub peak_1024_ticks_bytes: u64,
    #[serde(skip)]
    queue: VecDeque<u64>,
    #[serde(skip)]
    bucket: u64,
    #[serde(skip)]
    volume: u64,
}
#[derive(Default, Serialize)]
pub struct Fabric {
    pub links: BTreeMap<&'static str, Link>,
    pub examples: Vec<serde_json::Value>,
    pub cpu_wait: u64,
    pub dma_wait: u64,
    pub access_count: u64,
    #[serde(skip)]
    dma_tail: u64,
}
impl Fabric {
    pub fn transfer(
        &mut self,
        policy: &str,
        master: &str,
        region: &'static str,
        addr: u32,
        bytes: u64,
        width: u64,
        write: bool,
        at: u64,
        duration: u64,
    ) -> u64 {
        let dma = master == "DMA1";
        let serialized = matches!(policy, "shared" | "split");
        let path = match region {
            "AXI" | "Flash" | "SDRAM" | "QSPI" => "D1",
            "SRAM1" | "SRAM2" | "SRAM3" | "MMIO" => "D2",
            "SRAM4" | "Backup" => "D3",
            _ => "private",
        };
        let bridge = path == "D1" && dma || path == "D2" && !dma || path == "D3";
        let stages = [
            region,
            if policy == "shared" && path != "private" {
                path
            } else {
                ""
            },
            if policy == "shared" && bridge {
                "bridge"
            } else {
                ""
            },
        ];
        let mut start = at;
        if serialized && dma {
            start = start.max(self.dma_tail);
        }
        for key in stages {
            if key.is_empty() {
                continue;
            }
            let l = self.links.entry(key).or_default();
            if serialized || policy == "dma-first" {
                start = start.max(l.last_completion)
            }
        }
        let end = start + duration;
        let wait = start - at;
        if dma {
            self.dma_wait += wait;
            if serialized {
                self.dma_tail = end
            }
        } else {
            self.cpu_wait += wait
        }
        self.access_count += 1;
        for key in stages {
            if key.is_empty() {
                continue;
            }
            let l = self.links.get_mut(key).unwrap();
            l.transactions += 1;
            l.bytes += bytes;
            l.demand += duration;
            l.wait += wait;
            if at / 1024 != l.bucket {
                l.bucket = at / 1024;
                l.volume = 0
            }
            l.volume += bytes;
            l.peak_1024_ticks_bytes = l.peak_1024_ticks_bytes.max(l.volume);
            if serialized || policy == "dma-first" && dma {
                while l.queue.front().is_some_and(|x| *x <= at) {
                    l.queue.pop_front();
                }
                // Saturated depth is indicated by 65. Last completion remains exact.
                if l.queue.len() == 65 {
                    l.queue.pop_front();
                }
                l.queue.push_back(end);
                l.max_depth = l.max_depth.max(l.queue.len());
                l.last_completion = end;
            }
        }
        if self.examples.len() < 64 || (dma && self.examples.len() < 96) {
            self.examples.push(serde_json::json!({"master":master,"region":region,"address":addr,"request":at,"start":start,"finish":end,"wait":wait,"bytes":bytes,"width_bits":width,"write":write,"stages":stages,"ordering":policy,"response_unknown":matches!(region,"MMIO"|"Other"|"PPB")}));
        }
        wait
    }
}
