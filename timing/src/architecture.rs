use crate::{ensure, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub schema: u32,
    #[serde(default = "buffer")]
    pub fetch_bytes: u32,
    #[serde(default)]
    pub predictor: bool,
    #[serde(default)]
    pub slow_fp: bool,
    #[serde(default)]
    pub closed_rows: bool,
    #[serde(default)]
    pub suppress_failed_frontend: bool,
    #[serde(default)]
    pub critical_word: bool,
    #[serde(default)]
    pub qspi_prescaler: Option<u32>,

    pub processor: String,
    pub hse_hz: u64,
    pub prior: String,
    pub pair_simple: bool,
    pub redirect_ticks: Option<u32>,
    pub cache: String,
    pub line_bytes: u32,
    pub i_sets: u32,
    pub i_ways: u32,
    pub d_sets: u32,
    pub d_ways: u32,
    pub replacement: String,
    pub mpu: String,
    pub bus: String,
    pub sdram: String,
    pub sdclk_hz: u64,
    pub refresh: String,
    pub qspi: String,
    pub calibration: Option<Value>,
    pub relocate: Option<Move>,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Move {
    pub symbol: String,
    pub to: u32,
}
fn buffer() -> u32 {
    8
}
impl Default for Profile {
    fn default() -> Self {
        serde_json::from_str(include_str!("../profiles/h750.json")).unwrap()
    }
}
impl Profile {
    pub fn check(&self) -> Result<()> {
        ensure(
            self.schema == 1 && self.processor == "STM32H750xB" && self.calibration.is_none(),
            "unknown profile or unavailable calibration",
        )?;
        ensure(
            self.hse_hz == 16000000 && (10000000..=166000000).contains(&self.sdclk_hz),
            "unsupported clock",
        )?;
        ensure(
            (
                self.line_bytes,
                self.i_sets,
                self.i_ways,
                self.d_sets,
                self.d_ways,
            ) == (32, 256, 2, 128, 4),
            "cache geometry",
        )?;
        ensure(
            matches!(self.prior.as_str(), "gcc" | "llvm")
                && matches!(
                    self.cache.as_str(),
                    "cold" | "off" | "observed" | "i-only" | "d-only" | "requested"
                )
                && matches!(self.replacement.as_str(), "lru" | "fifo")
                && matches!(self.mpu.as_str(), "libDaisy-v8-assumed" | "background")
                && matches!(
                    self.bus.as_str(),
                    "separate" | "dma-first" | "shared" | "split"
                )
                && matches!(self.refresh.as_str(), "counter" | "device" | "ignore")
                && matches!(
                    self.sdram.as_str(),
                    "MSA-conditional" | "MSB-conditional" | "device-minima"
                )
                && matches!(self.qspi.as_str(), "EB-first" | "continuous"),
            "unknown scenario",
        )?;
        ensure(
            matches!(self.fetch_bytes, 0 | 8 | 32)
                && self.qspi_prescaler.is_none_or(|v| (1..=256).contains(&v))
                && self.redirect_ticks.unwrap_or(0) <= 32,
            "invalid scenario bounds",
        )?;
        Ok(())
    }
}
pub fn reg(h: &Value, addr: u32) -> u64 {
    h["start"]["registers"][format!("{addr:#x}")]
        .as_u64()
        .unwrap_or(0)
}
pub fn config(h: &Value, p: &Profile) -> Result<Value> {
    p.check()?;
    let boards: Value = serde_json::from_str(include_str!("../profiles/boards.json"))?;
    let board = &boards[h["board"].as_str().ok_or("board missing")?];
    ensure(!board.is_null(), "unsupported board")?;
    let r = |off: u32| reg(h, 0x58024400 + off);
    let sel = r(0x28);
    let pll = |m: u64, div: u64, shift: u32| {
        if m == 0 {
            None
        } else {
            Some(
                p.hse_hz as f64 * ((div & 511) + 1) as f64
                    / m as f64
                    / (((div >> shift) & 127) + 1) as f64,
            )
        }
    };
    let div = |x: u64| [1, 1, 1, 1, 1, 1, 1, 1, 2, 4, 8, 16, 64, 128, 256, 512][(x & 15) as usize];
    let d1 = r(0x18);
    let core = h["monitor"]["clock"]["core_hz"]
        .as_u64()
        .ok_or("no virtual RCC readout")?;
    ensure(core > 0 && core <= 480000000, "invalid RCC frequency")?;
    let mut verified = false;
    let pll1 = pll((sel >> 4) & 63, r(0x30), 9);
    if r(16) >> 3 & 7 == 3
        && sel & 3 == 2
        && r(0x2c) & 1 == 0
        && !h["handoff"].as_bool().unwrap_or(true)
    {
        if let Some(f) = pll1 {
            verified = ((f / div(d1 >> 8) as f64) - core as f64).abs() < 1.;
            ensure(verified, "RCC and PLL1 disagree")?;
        }
    }
    let hclk = core / div(d1);
    let apb = [r(28) >> 4, r(28) >> 8, d1 >> 4, r(32) >> 4]
        .map(|x| hclk / [1, 1, 1, 1, 2, 4, 8, 16][(x & 7) as usize]);
    ensure(
        hclk > 0 && apb.iter().all(|&x| x > 0),
        "invalid derived bus frequency",
    )?;
    let pll3 = pll(sel >> 20 & 63, r(64), 9);
    let slot = crate::trace::num(&h["start"], "slot_hz")?;
    let sai = reg(h, 0x40015804);
    let d = sai >> 20 & 63;
    let fs = pll3
        .filter(|_| d > 0 && r(80) & 7 == 2 && sai & (1 << 26) == 0 && r(44) & (1 << 8) == 0)
        .map(|k| k / 256. / d as f64);
    let dma = &h["start"]["dma"];
    let words = dma[1]["length"].as_u64().ok_or("no DMA readout")?;
    let framed = slot > 0
        && words != 0
        && words % 4 == 0
        && dma[0]["length"] == words
        && reg(h, 0x40020800) & 127 == 87
        && reg(h, 0x40020804) & 127 == 88
        && reg(h, 0x4001580c) & 255 == 63
        && (reg(h, 0x40015810) >> 8) & 15 == 1
        && reg(h, 0x40020010) & 0x7f41 == 0x5541
        && reg(h, 0x40020028) & 0x7f41 == 0x5501;
    let frames = framed.then_some(words / 4);
    let stable = [
        0x58024410, 0x58024418, 0x58024428, 0x58024430, 0x58024440, 0x58024450, 0x40015804,
        0x4001580c, 0x40015810,
    ]
    .iter()
    .all(|a| {
        let key = format!("{a:#x}");
        h["start"]["registers"][&key] == h["end"]["registers"][&key]
    });
    let rate = fs.filter(|f| framed && stable && ((2. * f).round() - slot as f64).abs() < 1.);
    let budget = rate
        .filter(|_| verified)
        .map(|f| core as f64 * (words / 4) as f64 / f);
    let refresh = (reg(h, 0x52004154) >> 1) & 8191;
    let ccr = reg(h, 0xe000ed14);
    Ok(
        json!({"board_profile":board,"core_hz":core,"core_verified":verified,"stable_endpoints":stable,
 "pll_source_bits":sel&3,"pll1_p_hz":pll1,"hclk_hz":hclk,"apb_hz":apb,"timer_default_hz":apb.map(|v|if v<hclk{2*v}else{v}),
 "pll3_p_hz":pll3,"slot_hz":slot,"sample_hz":rate,"frames":frames,"cycle_budget":budget,
 "period_us":rate.map(|f|1e6*(words/4)as f64/f),"callbacks_hz":rate.map(|f|f/(words/4)as f64),
 "dma_words":words,"flash_ws":reg(h,0x52002000)&15,"ccr_ic":ccr>>17&1,"ccr_dc":ccr>>16&1,
 "sdtr":reg(h,0x52004148),"refresh_count":refresh,"refresh_us_assuming_sdclk":(refresh>0).then_some((refresh+1)as f64*1e6/p.sdclk_hz as f64),
 "pll2_integer_r_hz":pll(sel>>12&63,r(56),24),"pll2_fraction_readback":r(60),
 "mpu_enabled":reg(h,0xe000ed94)&1,"mpu_regions":if h["boot_mpu"].is_array(){"recovered from matched separate boot"}else{"unavailable at warm attach"},"sai_div":d,
 "effective_physical_cache":null,"cache_reset_bits":0,"requested_ccr":h["boot_ccr"],"boot_identity":h["boot_identity"],"pll_source":match sel&3{0=>"HSI",1=>"CSI",2=>"HSE",_=>"none"},"fmc_selector":r(76)&3,"qspi_selector":r(76)>>4&3,"cache_basis":"observed CCR is virtual only. Cold both is a conditional scenario.","qspi_div":p.qspi_prescaler.unwrap_or(2),"qspi_div_basis":"libDaisy prescaler 1 scenario, verify on hardware","qspi_div_readback":1+(reg(h,0x52005000)>>24),"handoff":h["handoff"]}),
    )
}
