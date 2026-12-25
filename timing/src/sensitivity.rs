use crate::{analyze, architecture::Profile, Result};
use serde_json::{json, Value};
use std::path::Path;
pub fn run(path: &Path, r: &Value, p: &Profile, level: u8) -> Result<Value> {
    let mut results = Vec::new();
    for name in [
        "llvm",
        "off",
        "fifo",
        "dma-first",
        "device",
        "observed",
        "no-pair",
        "i-only",
        "d-only",
        "shared",
        "split",
        "closed-rows",
        "slow-fp",
        "critical",
        "static",
        "bimodal",
        "linear32",
        "scalar-fetch",
        "continuous",
        "96MHz",
        "skip-overlap",
    ] {
        let mut q = p.clone();
        match name {
            "llvm" => q.prior = "llvm".into(),
            "off" | "observed" | "i-only" | "d-only" => q.cache = name.into(),
            "fifo" => q.replacement = "fifo".into(),
            "dma-first" | "shared" | "split" => q.bus = name.into(),
            "device" => q.refresh = "device".into(),
            "no-pair" => q.pair_simple = false,
            "closed-rows" => q.closed_rows = true,
            "slow-fp" => q.slow_fp = true,
            "critical" => q.critical_word = true,
            "static" | "bimodal" => {
                q.predictor = name == "bimodal";
                q.redirect_ticks = Some(2);
            }
            "linear32" => q.fetch_bytes = 32,
            "scalar-fetch" => q.fetch_bytes = 0,
            "continuous" => q.qspi = "continuous".into(),
            "96MHz" => q.sdclk_hz = 96_000_000,
            "skip-overlap" => q.suppress_failed_frontend = true,
            _ => unreachable!(),
        }
        let alt = analyze(path, None, &q, level)?;
        let delta = |a: &Value, b: &Value| b.as_i64().zip(a.as_i64()).map(|(b, a)| b - a);
        let x = &alt["with_memory"]["cycles"];
        let peak = &alt["callback"]["conditional_cycles"]["max"];
        results.push(json!({"name":name,"timing_evidence":alt["timing_evidence"],"window":x,"delta":delta(&r["with_memory"]["cycles"],x),
     "peak":peak,"peak_delta":delta(&r["callback"]["conditional_cycles"]["max"],peak),
     "mean":alt["callback"]["conditional_cycles"]["mean"],"pipeline":alt["pipeline"]["cycles"],
     "i":alt["cache"]["instruction"]["misses"],"d":alt["cache"]["data"]["misses"],
     "wait":alt["fabric"]["cpu_wait"],"fetch_reuse":alt["cache_detail"]["fetch_buffer_hits"],"fetch":alt["with_memory"]["memory_wait"],"pairs":alt["with_memory"]["pairs"]}));
    }
    results.sort_by_key(|x| std::cmp::Reverse(x["delta"].as_i64().unwrap_or(0).unsigned_abs()));
    let mut eligibility = r["eligibility"].clone();
    if r["with_memory"]["cycles"].is_number() {
        eligibility["sensitivity"] = json!({"category":"modeled","available":true,"conditional":true,"reasons":eligibility["cost"]["reasons"]});
    }
    Ok(
        json!({"schema":2,"timing_evidence":r["timing_evidence"],"eligibility":eligibility,"device_service":r["device_service"],"firmware":r["firmware"],"warning":"Class A. One scenario change per row, ranked by absolute window delta. No physical bounds.","base":p,"window":r["with_memory"]["cycles"],"peak":r["callback"]["conditional_cycles"]["max"],"scenarios":results}),
    )
}
