use serde_json::{json, Value};
pub fn make(r: &Value) -> Value {
    let mut rows = vec![];
    let mut note = |name: &str,
                    measure: Value,
                    action: &str,
                    mechanism: &str,
                    constraints: &str,
                    kind: &str| {
        rows.push(json!({"subject":name,"observation":measure,"candidate":action,"mechanism":mechanism,"constraints":constraints,
 "confidence":kind,"validation":"Paired physical runs with unchanged inputs, output parity and deadline checks required."}))
    };
    let hot = &r["functions"][0];
    let fname = hot["name"].as_str().unwrap_or("window");
    if r["coverage"]["filtered"] == true {
        return json!([]);
    }
    let ext = r["traffic"]["CPU/SDRAM"]["bytes"].as_u64().unwrap_or(0);
    if ext > 0 {
        let row = r["by_symbol"].as_array().and_then(|v| {
            v.iter()
                .find(|s| s["name"].as_str().is_some_and(|n| n.starts_with("SDRAM/")))
        });
        note(row.and_then(|s|s["name"].as_str()).unwrap_or("SDRAM"),json!({"external_bytes":ext,"top_object":row}),
 "Measure reuse and consider tiling a CPU-only working set in AXI SRAM.","Fewer FMC transactions.",
 "Size tiles against unused linker space, stack and heap. Preserve DMA addresses, alignment and synchronization.","observed demand")
    }
    if let Some(raw) = r["traffic"].as_object() {
        for (name, t) in raw {
            if !name.starts_with("CPU/") {
                continue;
            }
            let mis = t["aligned_fault_risk"].as_u64().unwrap_or(0);
            if mis > 0 {
                note(
                    name,
                    json!({"unnaturally_aligned":mis}),
                    "Inspect packed or split fields.",
                    "Reduce split transfers.",
                    "Preserve ABI, access width and device semantics.",
                    "observed width",
                )
            }
            let n = t["reads"].as_u64().unwrap_or(0) + t["writes"].as_u64().unwrap_or(0);
            if n >= 128 && t["sequential"].as_u64().unwrap_or(0) * 8 < n && !name.ends_with("MMIO")
            {
                note(
                    name,
                    json!({"operations":n,"sequential":t["sequential"]}),
                    "Inspect stride within each array.",
                    "Improve line use if a stream is truly sparse.",
                    "Interleaved streams and stack traffic confound regional ratios.",
                    "screen only",
                )
            }
        }
    }
    if r["cache"]["instruction"]["misses"].as_u64().unwrap_or(0) > 0 && !hot.is_null() {
        note(fname,json!({"slots":hot["count"],"whole_window_i_misses":r["cache"]["instruction"]["misses"]}),
 "Test a code-only ITCM mapping with an explicit symbol and free destination.","Remove flash or XIP fetch dependence.",
 "Miss attribution is global. Verify 64 KiB capacity, boot copy, literals, branch reach and interrupts.","scenario only")
    }
    if r["cache"]["data"]["set_pressure"].as_u64().unwrap_or(0) > 0 {
        note(
            "D-cache",
            r["cache"]["data"].clone(),
            "Test padding or different alignment.",
            "Reduce same-set competition.",
            "Revisits are not proof of conflicts. Check capacity and cold state separately.",
            "scenario only",
        )
    }
    let fp = r["pipeline"]["waits"]
        .as_object()
        .map(|m| {
            m.iter()
                .filter(|(k, _)| k.starts_with('s') && *k != "sp")
                .map(|(_, v)| v.as_u64().unwrap_or(0))
                .sum::<u64>()
        })
        .unwrap_or(0);
    if fp > 0 {
        note(
            "FP registers",
            json!({"prior_waits":fp}),
            "Compare independent channel ordering.",
            "Hide result latency.",
            "Respect recurrence and floating-point output. Requires rebuilt trace.",
            "compiler prior",
        )
    }
    for k in ["divide", "divfp", "sqrtfp"] {
        if r["instruction_mix"][k].as_u64().unwrap_or(0) > 3 {
            note(
                k,
                r["instruction_mix"][k].clone(),
                "Check whether operands are invariant.",
                "Move invariant work outside sample loop.",
                "Do not alter exceptions, rounding or denormal behavior.",
                "slot observation",
            )
        }
    }
    for row in r["functions"].as_array().into_iter().flatten() {
        let name = row["name"].as_str().unwrap_or("");
        if ["sinf", "powf", "expf", "tanhf", "cosf"]
            .iter()
            .any(|n| name.contains(n))
        {
            note(
                name,
                row.clone(),
                "Check repeated library evaluation.",
                "Reuse equivalent results if arguments repeat.",
                "Preserve precision and validate with a new build.",
                "observed hot function",
            )
        }
    }
    if r["configuration"]["frames"]
        .as_u64()
        .is_some_and(|n| n <= 16)
    {
        note(
            "Audio IRQ",
            json!({"frames":r["configuration"]["frames"],"vectors":r["interrupts"]["entries"]}),
            "Compare a larger block in a fresh capture.",
            "Amortize per-interrupt work.",
            "Check latency, DSP state and actual IRQ rate.",
            "derived cadence",
        )
    }
    Value::Array(rows)
}
