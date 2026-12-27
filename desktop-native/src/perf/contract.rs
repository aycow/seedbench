//! Compact continuous-profile envelope, validated once on the I/O worker.
//! A missing extension is a legacy capture. A rejected extension never silently
//! falls back to presenting legacy costs as a new prediction.
use super::*;
use serde::Deserialize;
pub type Point = (u32, u32, f64, u8);

#[derive(Default)]
pub struct Series {
    pub points: Vec<Point>,
    pub peak: usize,
    pub warning: Option<usize>,
    pub rare: usize,
}
fn number(x: &Value) -> bool {
    x.as_f64().is_some_and(|v| (0.0..=1e12).contains(&v))
}
fn text_field(x: &Value, limit: usize) -> bool {
    x.as_str()
        .is_some_and(|s| !s.is_empty() && s.len() <= limit && !s.contains('\0'))
}
pub(super) fn read(r: &Value) -> Result<Option<Series>, &'static str> {
    let Some(m) = r.get("m30") else {
        return Ok(None);
    };
    if m["schema"] != 1 || !m["available"].is_boolean() {
        return Err("Unknown performance report format. Capture again with this version.");
    }
    for k in [
        "unsupported_features",
        "optimization_candidates",
        "evidence_limitations",
    ] {
        if m["available"] == false && k != "evidence_limitations" {
            continue;
        }
        if !m[k].is_array()
            || items(&m[k]).len() > 128
            || items(&m[k]).iter().any(|s| !text_field(s, 4096))
        {
            return Err("Missing or oversized evidence details");
        }
    }
    if m["available"] == false {
        if items(&m["evidence_limitations"]).is_empty() {
            return Err("Missing evidence status");
        }
        return Ok(Some(Series::default()));
    }
    let cfg = &r["configuration"];
    if !(cfg["core_verified"] == true
        && cfg["stable_endpoints"] == true
        && cfg["core_hz"] == m["core_hz"]
        && cfg["hclk_hz"] == 200_000_000
        && cfg["frames"] == m["block_size"]
        && cfg["sample_hz"] == m["sample_rate"]
        && cfg["handoff"] == false
        && r["coverage"]["constant_configuration"] == true
        && r["trace"]["drops"] == 0
        && r["trace"]["reason"] != "storage"
        && m["analyzer_sha256"]
            .as_str()
            .is_some_and(|h| h.len() == 64 && h.bytes().all(|x| x.is_ascii_hexdigit())))
    {
        return Err("Capture does not confirm this timing profile");
    }
    let nrows = n(&m["observed_callbacks"]);
    let ns = n(&m["sampled_callbacks"]);
    let p = m["period"].as_f64().ok_or("Missing callback period")?;
    let hz = m["core_hz"].as_f64().ok_or("Missing core clock")?;
    let sr = m["sample_rate"].as_f64().ok_or("Missing audio clock")?;
    let frames = n(&m["block_size"]);
    if m["firmware_identity"] != r["firmware"]
        || m["hardware_profile"] != "Seed3 internal"
        || r["board"] != "seed3"
        || !matches!(m["model_version"].as_str(), Some("M30.1" | "M31.1"))
        || !matches!(m["execution_scope"].as_str(), Some("callback" | "service"))
        || hz != 400_000_000.
        || ![48000., 96000.]
            .iter()
            .any(|rate| (sr / rate - 1.).abs() < 0.01)
        || !(1..=256).contains(&frames)
        || p < 1.
        || (p - hz * frames as f64 / sr).abs() > 1.
        || !(1..=30000).contains(&nrows)
        || !(1..=64).contains(&ns)
        || ns > nrows
        || !m["sampling_coverage"]
            .as_f64()
            .is_some_and(|v| v > 0. && v <= 1.)
        || !m["nonstationary"].is_boolean()
        || (!m["period_blocks"].is_null() && !(1..=nrows).contains(&n(&m["period_blocks"])))
    {
        return Err("Unsupported hardware, clock, model or observation window");
    }
    let q = &m["quantiles"];
    let mut prev = 0.;
    for k in ["p50", "p90", "p95", "p99", "max"] {
        let x = q[k].as_f64().ok_or("Missing quantile")?;
        if !(prev..=1e12).contains(&x) || x <= 0. {
            return Err("Inconsistent quantiles");
        }
        prev = x;
    }
    let band = &m["prediction_intervals"];
    if !number(&q["mean"])
        || q["mean"]
            .as_f64()
            .is_none_or(|v| v <= 0. || v > prev + 0.01)
        || items(band).len() != 2
        || !items(band).iter().all(number)
        || num(&band[0]) > num(&q["p50"])
        || num(&band[1]) < num(&q["p50"])
        || !matches!(
            m["deadline_classification"].as_str(),
            Some(
                "Comfortable"
                    | "Within budget"
                    | "Elevated demand"
                    | "Near deadline"
                    | "Likely overload"
                    | "Insufficient evidence"
            )
        )
        || (matches!(
            m["deadline_classification"].as_str(),
            Some("Comfortable" | "Within budget" | "Elevated demand")
        ) && prev >= p)
    {
        return Err("Invalid timing distribution or deadline classification");
    }
    let states = items(&m["execution_states"]);
    let missing = m["deadline_classification"] == "Insufficient evidence";
    let ratio = prev / p;
    let shifted = m["nonstationary"] == true
        || (n(&m["distinct_signatures"]) > states.len() as u64 && ratio > 0.6);
    let expected = if ratio >= 1. {
        "Likely overload"
    } else if shifted || ratio >= 0.85 {
        "Near deadline"
    } else if ratio >= 0.60 {
        if m["model_version"] == "M31.1" {
            "Elevated demand"
        } else {
            "Within budget"
        }
    } else {
        "Comfortable"
    };
    if !missing && (nrows < 64 || m["deadline_classification"] != expected) {
        return Err("Deadline decision disagrees with the observation window");
    }
    if !(1..=256).contains(&states.len()) || items(&m["timeline"]).len() != nrows as usize {
        return Err("Missing or excessive timeline data");
    }
    use std::collections::BTreeMap;
    let mut counts = BTreeMap::new();
    let mut points = Vec::with_capacity(nrows as usize);

    let mut warning = None;
    let mut samples = 0u64;
    let mut highest = 0.;
    for (i, row) in items(&m["timeline"]).iter().enumerate() {
        let (id, ins, cost, flag) =
            Point::deserialize(row).map_err(|_| "Invalid callback point")?;
        if ins == 0 || cost <= 0. || cost > 1e12 || flag > 1 {
            return Err("Invalid callback value");
        }
        let e = counts
            .entry(id as u64)
            .or_insert((0u64, 0u64, i, i, 0., 0f64, 0u64));
        e.0 += 1;
        e.1 += flag as u64;
        e.3 = i;
        e.4 += cost;
        e.5 = e.5.max(cost);
        e.6 += ins as u64;
        samples += flag as u64;
        if cost > highest {
            highest = cost;
        }
        if cost >= p && warning.is_none() {
            warning = Some(i)
        }
        points.push((id, ins, cost, flag));
    }
    if ns != samples || counts.len() != states.len() {
        return Err("Sample or state count mismatch");
    }
    let mut rare = 0;
    let mut least = u64::MAX;
    for s in states {
        let (count, samples, first, last, sum, highest, issued) = counts
            .remove(&s["id"].as_u64().ok_or("Invalid state ID")?)
            .ok_or("Duplicate or missing state")?;
        if samples == 0
            || s["count"] != count
            || s["samples"] != samples
            || s["first"] != first
            || s["last"] != last
            || !["cycles", "peak", "instructions"]
                .iter()
                .all(|k| number(&s[*k]))
            || (sum / count as f64 - s["cycles"].as_f64().unwrap()).abs() > 0.01
            || (highest - s["peak"].as_f64().unwrap()).abs() > 0.01
            || (issued as f64 / count as f64 - s["instructions"].as_f64().unwrap()).abs() > 0.50001
        {
            return Err("State summary disagrees with timeline");
        }
        if count < least {
            least = count;
            rare = first;
        }
    }
    for (k, max) in [("hotspots", 64), ("steps", 256)] {
        if !m[k].is_array() || items(&m[k]).len() > max {
            return Err("Missing or excessive instruction detail");
        }
    }
    for x in items(&m["hotspots"]).iter().chain(items(&m["steps"])) {
        let pc = &x["pc"];
        let valid_pc = pc.as_u64().is_some_and(|u| u <= u32::MAX as u64)
            || pc
                .as_str()
                .and_then(|s| s.strip_prefix("0x"))
                .is_some_and(|s| s.len() <= 8 && u32::from_str_radix(s, 16).is_ok());
        if !valid_pc
            || ["display", "source", "name"]
                .iter()
                .any(|k| !x[*k].is_null() && !text_field(&x[*k], 4096))
        {
            return Err("Invalid instruction or symbol identity");
        }
    }
    for x in items(&m["hotspots"]) {
        if !number(&x["cycles"])
            || !number(&x["instructions"])
            || !(text_field(&x["name"], 4096) || text_field(&x["pc"], 32) || x["pc"].is_u64())
        {
            return Err("Invalid hotspot");
        }
    }
    for x in items(&m["steps"]) {
        if !text_field(&x["op"], 512)
            || !(text_field(&x["pc"], 32) || x["pc"].is_u64())
            || !(text_field(&x["unit"], 128) || x["unit"].is_u64())
            || ![
                "issue", "done", "wait", "mem", "data", "busy", "branch", "bound",
            ]
            .iter()
            .all(|k| number(&x[*k]))
            || num(&x["done"]) < num(&x["issue"])
            || !x["pair"].is_boolean()
        {
            return Err("Invalid execution step");
        }
    }
    if !m["memory_statistics"].is_object() {
        return Err("Missing memory statistics");
    }
    if let Some(v) = m.get("signatures") {
        if items(v).len() != points.len() || items(v).iter().any(|s| !text_field(s, 128)) {
            return Err("Invalid signatures");
        }
    }
    let peak = {
        let index = &m["peak_index"];
        let i = index.as_u64().ok_or("Missing peak index")? as usize;
        if points
            .get(i)
            .is_none_or(|x| x.3 != 1 || (x.2 - highest).abs() > 0.01)
        {
            return Err("Peak must reference an analyzed path");
        }
        i
    };
    let mut cycles = points.iter().map(|x| x.2).collect::<Vec<_>>();
    cycles.sort_by(f64::total_cmp);
    for (k, pct) in [
        ("p50", 50),
        ("p90", 90),
        ("p95", 95),
        ("p99", 99),
        ("max", 100),
    ] {
        let x = (cycles.len() - 1) as f64 * pct as f64 / 100.;
        let i = x as usize;
        let v = cycles[i] + (cycles[(i + 1).min(cycles.len() - 1)] - cycles[i]) * x.fract();
        if (v - q[k].as_f64().unwrap()).abs() > 0.01 {
            return Err("Quantiles disagree with the timeline");
        }
    }
    if (cycles.iter().sum::<f64>() / nrows as f64 - q["mean"].as_f64().unwrap()).abs() > 0.01
        || (m["sampling_coverage"].as_f64().unwrap() - 1.).abs() > 0.00001
        || m["sampling_fraction"]
            .as_f64()
            .is_none_or(|x| (x - ns as f64 / nrows as f64).abs() > 0.00001)
        || ["i_misses", "d_misses", "writebacks", "cold", "warm"]
            .iter()
            .any(|k| !number(&m["memory_statistics"][*k]))
    {
        return Err("Inconsistent sampling or memory summary");
    }
    Ok(Some(Series {
        points,
        peak,
        warning,
        rare,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(size: usize) -> Value {
        let firmware = "1".repeat(64);
        let mut timeline = vec![json!([0, 250, 450, 0]); size];
        timeline[0][3] = json!(1);
        let m = json!({
            "schema":1,"available":true,"model_version":"M30.1",
            "firmware_identity":firmware,"analyzer_sha256":"2".repeat(64),
            "hardware_profile":"Seed3 internal","execution_scope":"callback",
            "core_hz":400000000,"sample_rate":48000,"block_size":48,"period":400000,
            "observed_callbacks":size,"sampled_callbacks":1,"sampling_coverage":1.0,
            "sampling_fraction":1./size as f64,"nonstationary":false,
            "execution_states":[{"id":0,"samples":1,"count":size,"first":0,"last":size-1,
                "instructions":250,"cycles":450,"peak":450}],
            "quantiles":{"mean":450,"p50":450,"p90":450,"p95":450,"p99":450,"max":450},
            "prediction_intervals":[100,800],"peak_index":0,
            "deadline_classification":if size>=64{"Comfortable"}else{"Insufficient evidence"},
            "timeline":timeline,"steps":[],"hotspots":[],
            "memory_statistics":{"i_misses":0,"d_misses":0,"writebacks":0,"cold":460,"warm":430},
            "unsupported_features":[],"optimization_candidates":[],"evidence_limitations":[]
        });
        json!({"board":"seed3","firmware":firmware,"m30":m,
            "configuration":{"core_verified":true,"stable_endpoints":true,"core_hz":400000000,
                "hclk_hz":200000000,"frames":48,"sample_hz":48000,"handoff":false},
            "coverage":{"constant_configuration":true},"trace":{"drops":0,"reason":"callbacks"},
            "desktop":{"panel":{"controls":[]},"input":"demo"}})
    }
    #[test]
    fn archived_and_current_reports_have_distinct_labels() {
        for (version, elevated) in [("M30.1", "Within budget"), ("M31.1", "Elevated demand")] {
            let mut r = sample(64);
            r["m30"]["model_version"] = json!(version);
            assert!(read(&r).is_ok());
            for key in ["p50", "p90", "p95", "p99", "mean", "max"] {
                r["m30"]["quantiles"][key] = json!(250000);
            }
            for p in r["m30"]["timeline"].as_array_mut().unwrap() {
                p[2] = json!(250000);
            }
            r["m30"]["prediction_intervals"] = json!([200000, 300000]);
            r["m30"]["execution_states"][0]["cycles"] = json!(250000);
            r["m30"]["execution_states"][0]["peak"] = json!(250000);
            r["m30"]["deadline_classification"] = json!(elevated);
            read(&r).unwrap().unwrap();
            r["m30"]["model_version"] = json!("M99.1");
            assert!(read(&r).is_err());
        }
    }
    #[test]
    fn rejects_inconsistent_evidence() {
        let valid = sample(256);
        assert_eq!(read(&valid).unwrap().unwrap().points.len(), 256);
        for (pointer, v) in [
            ("/m30/schema", json!(2)),
            ("/m30/firmware_identity", json!("stale")),
            ("/m30/available", json!(null)),
            ("/m30/core_hz", json!(480000000)),
            ("/m30/quantiles/p95", json!(900)),
            ("/m30/quantiles/mean", json!(430)),
            ("/m30/period", json!(123)),
            ("/m30/observed_callbacks", json!(30001)),
            ("/m30/peak_index", json!(55)),
            ("/m30/prediction_intervals", json!([800, 100])),
            ("/m30/timeline/0/3", json!(0)),
            ("/m30/timeline/1/0", json!(5)),
            ("/m30/execution_states/0/peak", json!(550)),
            ("/m30/steps", json!([{}])),
            ("/m30/sampling_coverage", json!(0.6)),
            ("/m30/sampling_fraction", json!(1)),
            ("/m30/model_version", json!("M99")),
            ("/m30/deadline_classification", json!("Likely overload")),
            ("/configuration/stable_endpoints", json!(false)),
            ("/trace/drops", json!(2)),
        ] {
            let mut bad = valid.clone();
            *bad.pointer_mut(pointer).unwrap() = v;
            assert!(read(&bad).is_err(), "Accepted mutation {pointer}");
        }
    }
    #[test]
    fn absent_and_explicitly_unavailable_are_distinct() {
        let old = json!({"schema":2});
        assert!(read(&old).unwrap().is_none());
        let r = json!({"m30":{"schema":1,"available":false,"evidence_limitations":["SDRAM uncalibrated"]}});
        assert!(read(&r).unwrap().unwrap().points.is_empty());
        assert!(!workspace::qualified(&r["m30"]));
        let short = sample(1);
        assert!(read(&short).unwrap().is_some());
        assert!(!workspace::qualified(&short["m30"]));
    }
    #[test]
    fn suppress_unsupported_percentiles() {
        let r = sample(256);
        assert!(workspace::supported(&r["m30"], "p95"));
        assert!(!workspace::supported(&r["m30"], "p99"));
        let r = sample(500);
        assert!(workspace::supported(&r["m30"], "p99"));
        let r = sample(64);
        assert!(!workspace::supported(&r["m30"], "p95"));
    }
    #[test]
    fn current_requires_all_four_project_inputs() {
        let r = sample(64);
        let hash = txt(&r["firmware"]);
        let panel = &r["desktop"]["panel"];
        assert!(workspace::current(&r, &hash, "seed3", panel, "demo"));
        assert!(!workspace::current(&r, "old", "seed3", panel, "demo"));
        assert!(!workspace::current(&r, &hash, "seed2-dfm", panel, "demo"));
        assert!(!workspace::current(&r, &hash, "seed3", &json!({}), "demo"));
        assert!(!workspace::current(&r, &hash, "seed3", panel, "silence"));
    }
    #[test]
    fn continuous_limit_and_selection_reset() {
        let r = sample(30000);
        let series = read(&r).unwrap().unwrap();
        assert_eq!(series.points.len(), 30000);
        assert!(std::mem::size_of::<Point>() * series.points.capacity() <= 1 << 20);
        let mut state = workspace::Workspace::default();
        state.jump(29999);
        state.pinned = Some(199);
        state.window = Some((0, 256));
        state.reset_run();
        assert_eq!(state.selected, 0);
        assert!(state.window.is_none() && state.pinned.is_none());
    }
    #[test]
    fn state_aware_defaults_and_custom_limits() {
        let mut a = Analyzer::standard();
        assert_eq!(a.preset, 1);
        assert!(!a.ws.legacy);
        let mut req = json!({"preset":"standard","hardware":{"controls":[]}});
        a.extend_request(&mut req);
        assert_eq!(req["m30"], true);
        assert_eq!(req["hardware_profile"], "seed3");
        assert!(req["hardware"].is_object());
        a.preset = 3;
        a.ws.seed = 123;
        a.ws.observe = 30000;
        a.ws.samples = 64;
        a.ws.scope = 1;
        a.extend_request(&mut req);
        assert_eq!(req["seed"], 123);
        assert_eq!(req["observe"], 30000);
        assert_eq!(req["samples"], 64);
        assert_eq!(req["scope"], "service");
    }
    #[test]
    fn render_overview_at_supported_logical_sizes() {
        let r = sample(256);
        let series = read(&r).unwrap().unwrap();
        for (w, h) in [
            (1024., 768.),
            (1366., 768.),
            (1920., 1080.),
            (2048., 1152.),
            (2560., 1440.),
        ] {
            let ctx = Context::default();
            theme(&ctx);
            let mut state = workspace::Workspace::default();
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w - 95., h - 180.))),
                ..Default::default()
            };
            let frame = ctx.run(input, |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    state.overview(ui, &r["m30"], &series);
                });
            });
            let rendered = frame
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::Text(t) => Some(t.galley.text()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(" ");
            for value in [
                "Estimated callback demand",
                "Comfortable",
                "Typical demand",
                "P95",
                "Peak",
                "Timing",
                "Callbacks",
                "Execution states",
            ] {
                assert!(
                    rendered.to_lowercase().contains(&value.to_lowercase()),
                    "Missing {value} at {w}×{h}"
                );
            }
        }
    }
}
