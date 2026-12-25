use super::*;
use plots::{bars, kpis};
fn tune(ui: &mut Ui, p: &mut Value, key: &str, label: &str, options: &[&str]) {
    ui.label(label);
    let mut v = txt(&p[key]);
    ComboBox::from_id_salt(key)
        .selected_text(&v)
        .width(208.)
        .show_ui(ui, |ui| {
            for x in options {
                ui.selectable_value(&mut v, x.to_string(), *x);
            }
        });
    p[key] = json!(v);
    ui.end_row();
}
fn flag(ui: &mut Ui, p: &mut Value, key: &str, label: &str) {
    let mut x = p[key] == true;
    if ui.checkbox(&mut x, label).changed() {
        p[key] = json!(x)
    }
}
fn check_pair(a: &Value, b: &Value) -> Vec<&'static str> {
    let mut reasons = vec![];
    if a["phase_slots"]
        .as_object()
        .map(|x| x.keys().collect::<Vec<_>>())
        != b["phase_slots"]
            .as_object()
            .map(|x| x.keys().collect::<Vec<_>>())
    {
        reasons.push("phase coverage")
    }
    for (name, x, y) in [
        ("board", &a["board"], &b["board"]),
        (
            "input",
            &a["trace"]["stimulus_sha256"],
            &b["trace"]["stimulus_sha256"],
        ),
        (
            "sample rate",
            &a["configuration"]["sample_hz"],
            &b["configuration"]["sample_hz"],
        ),
        (
            "block size",
            &a["configuration"]["frames"],
            &b["configuration"]["frames"],
        ),
        ("limits", &a["trace"]["limits"], &b["trace"]["limits"]),
        ("work", &a["trace"]["pcm_bytes"], &b["trace"]["pcm_bytes"]),
        (
            "audio output",
            &a["trace"]["pcm_sha256"],
            &b["trace"]["pcm_sha256"],
        ),
        (
            "partial spans",
            &a["callback"]["partial"],
            &b["callback"]["partial"],
        ),
        (
            "hardware",
            &a["session"]["state_sha256"],
            &b["session"]["state_sha256"],
        ),
        (
            "events",
            &a["session"]["events_sha256"],
            &b["session"]["events_sha256"],
        ),
    ] {
        if (x != y || x.is_null())
            && !(a["trace"]["events_sha256"] == b["trace"]["events_sha256"]
                && a["firmware"] == b["firmware"]
                && x == y)
        {
            reasons.push(name)
        }
    }
    if items(&a["callback"]["samples"]).len() != items(&b["callback"]["samples"]).len() {
        reasons.push("callback count")
    }
    if a["eligibility"]["cost"]["available"] != true
        || b["eligibility"]["cost"]["available"] != true
    {
        reasons.push("unpriced execution")
    }
    if a["firmware"] != b["firmware"] && a["scenario"] != b["scenario"] {
        reasons.push("model changed with firmware")
    }
    reasons
}
impl Analyzer {
    pub(super) fn model_ui(&mut self, ui: &mut Ui, r: Option<&Value>) {
        title(ui, "Timing model   /   STM32H750");
        ui.horizontal_wrapped(|ui| {
            if ui.button("Reset defaults").clicked() {
                self.profile = profile()
            }
            if ui.button("Import profile").clicked() {
                self.file("Import profile")
            }
            if ui.button("Export profile").clicked() {
                self.file("Export profile")
            }
            if r.is_some() && ui.button("Compare on this trace").clicked() {
                self.replay(ui.ctx(), self.profile.clone());
            }
        });
        let p = &mut self.profile;
        ui.columns(2, |c| {
            Grid::new("model-fields").show(&mut c[0], |ui| {
                tune(
                    ui,
                    p,
                    "cache",
                    "Initial caches",
                    &["cold", "observed", "off", "i-only", "d-only", "requested"],
                );
                tune(ui, p, "replacement", "Replacement", &["lru", "fifo"]);
                tune(
                    ui,
                    p,
                    "mpu",
                    "Memory attributes",
                    &["libDaisy-v8-assumed", "background"],
                );
                tune(ui, p, "prior", "Scheduling prior", &["gcc", "llvm"]);
                tune(
                    ui,
                    p,
                    "bus",
                    "Arbitration",
                    &["separate", "shared", "split", "dma-first"],
                );
                tune(
                    ui,
                    p,
                    "sdram",
                    "SDRAM",
                    &["MSA-conditional", "MSB-conditional", "device-minima"],
                );
                tune(
                    ui,
                    p,
                    "refresh",
                    "Refresh",
                    &["counter", "device", "ignore"],
                );
                tune(ui, p, "qspi", "QSPI command", &["EB-first", "continuous"]);
            });
            let ui = &mut c[1];
            for (k, label) in [
                ("pair_simple", "Allow simple dual issue"),
                ("predictor", "Bimodal branch predictor"),
                ("slow_fp", "Additional FP latency"),
                ("critical_word", "Critical word first"),
                ("closed_rows", "Close SDRAM rows"),
                ("suppress_failed_frontend", "Overlap failed predicates"),
            ] {
                flag(ui, p, k, label)
            }
            ui.horizontal(|ui| {
                ui.label("Flash fetch");
                let mut b = p["fetch_bytes"].as_u64().unwrap_or(8);
                for j in [0, 8, 32] {
                    if ui.selectable_value(&mut b, j, format!("{j} B")).changed() {
                        p["fetch_bytes"] = json!(b)
                    }
                }
            });
            let mut t = n(&p["redirect_ticks"]);
            if ui
                .add(Slider::new(&mut t, 0..=12).text("Redirect ticks"))
                .changed()
            {
                p["redirect_ticks"] = json!(t)
            }
        });
        hint(ui,"Cold starts with empty I and D caches. Requested assumes both enabled after stock init. Observed uses virtual CCR, where Renode filters IC. Hardware state is unknown.");
        if let Some(r) = r {
            title(ui, "Evidence and limitations");
            let mut seen = std::collections::BTreeSet::new();
            for key in [
                "instructions",
                "memory",
                "cost",
                "budget",
                "trace",
                "hardware",
            ] {
                let v = &r["eligibility"][key];
                ui.horizontal(|ui| {
                    ui.strong(key);
                    ui.colored_label(
                        if v["available"] == true { TEAL } else { GOLD },
                        txt(&v["category"]),
                    );
                    if v["conditional"] == true {
                        hint(ui, "conditional")
                    }
                });
                for x in items(&v["reasons"]) {
                    let k = txt(&x["code"]);
                    if seen.insert(k.clone()) {
                        hint(ui, format!("{k}   ·   {}", txt(&x["message"])))
                    }
                }
            }
            for v in items(&r["limitations"]) {
                hint(ui, txt(v))
            }
        }
    }
    pub(super) fn sensitivity(&self, ui: &mut Ui, r: &Value, caches: bool) {
        let rows = items(&r["sensitivity"]["scenarios"]);
        let max = rows
            .iter()
            .map(|x| num(&x["delta"]).abs())
            .fold(1., f32::max);
        hint(
            ui,
            "Alternate minus baseline, in modeled ticks. These effects cannot be added.",
        );
        if rows.is_empty() {
            hint(
                ui,
                "Replay this trace with sensitivity enabled to compare scenarios.",
            );
        }
        for x in rows {
            let s = txt(&x["name"]);
            if caches
                && ![
                    "off",
                    "observed",
                    "i-only",
                    "d-only",
                    "fifo",
                    "critical",
                    "scalar-fetch",
                    "linear32",
                ]
                .contains(&s.as_str())
            {
                continue;
            }
            let (q, h) = ui.allocate_exact_size(vec2(ui.available_width(), 27.), Sense::hover());
            let p = ui.painter();
            label(p, q.left_center(), LEFT, s, 14., FG);
            let delta = num(&x["delta"]);
            let area = Rect::from_min_max(q.min + vec2(160., 9.), q.max - vec2(125., 9.));
            if area.is_positive() {
                bar(
                    p,
                    area,
                    delta.abs() / max,
                    if delta > 0. { GOLD } else { TEAL },
                )
            }
            mono(
                p,
                q.right_center(),
                RIGHT,
                if x["delta"].is_number() {
                    format!("{delta:+.0}")
                } else {
                    "—".into()
                },
                14.,
                FG,
            );
            h.on_hover_text(format!(
                "Window {} ticks   /   Peak callback {} ticks",
                val(&x["window"]),
                val(&x["peak"])
            ));
        }
    }
    pub(super) fn audio(&mut self, ui: &mut Ui, r: &Value) {
        tabs(
            ui,
            &mut self.sub,
            &["Callbacks", "Interrupts", "Processing", "Budget calculator"],
        );
        let cfg = &r["configuration"];
        let a = &r["callback"];
        let s = &a["conditional_cycles"];
        let samples = items(&a["samples"]);
        let svc = items(&r["service"]);
        plate(ui, ui.available_width(), |ui| {
            kpis(
                ui,
                &[
                    ("Derived Hz", val(&cfg["sample_hz"])),
                    ("Frames", val(&cfg["frames"])),
                    (
                        "Core MHz",
                        if cfg["core_hz"].is_number() {
                            format!("{:.0}", num(&cfg["core_hz"]) / 1e6)
                        } else {
                            "—".into()
                        },
                    ),
                    ("Block µs", val(&cfg["period_us"])),
                    ("Budget ticks", val(&cfg["cycle_budget"])),
                ],
            );
        });
        match self.sub {
            0 => {
                self.chart(ui, r, 205.);
                kpis(
                    ui,
                    &[
                        ("Minimum", val(&s["min"])),
                        ("Mean", val(&s["mean"])),
                        ("Median", val(&s["median"])),
                        ("Peak", val(&s["max"])),
                        ("Std dev", val(&s["sd_population"])),
                        ("p95", val(&s["p95"])),
                        ("p99", val(&s["p99"])),
                    ],
                );
                if samples.len() < 100 {
                    hint(ui, "Small sample. Percentiles describe this capture only.")
                }
                if let Some(x) = samples.get(self.selected) {
                    plate(ui, ui.available_width(), |ui| {
                        ui.horizontal_wrapped(|ui|{title(ui,&format!("Callback #{}",self.selected+1));
 if self.current.as_ref().is_some_and(|x|x.trace.is_some())&&ui.button("Inspect this callback  ›").clicked(){
 let trace=self.current.as_ref().unwrap().trace.clone();
 self.start(Work::Run(json!({"schema":1,"trace":trace,"profile":r["scenario"],"focus":self.selected,"sensitivity":false}),true),ui.ctx());
 }
 });
                        hint(ui,format!("Emulated {} → {} ns    /    Slots {} – {}    /    {} pipeline ticks",val(&x["start_ns"]),val(&x["end_ns"]),val(&x["start_slot"]),val(&x["end_slot"]),val(&x["pipeline"])));
                        for v in items(&r["cache_detail"]["per_callback"])
                            .iter()
                            .filter(|v| n(&v["callback"]) as usize == self.selected)
                        {
                            hint(
                                ui,
                                format!(
                                    "Modeled misses    I {}    D {}",
                                    v["i_misses"], v["d_misses"]
                                ),
                            )
                        }
                    });
                }
                hint(
                    ui,
                    format!(
                        "{}   ·   {} nominal callbacks/s   ·   {} DMA words   ·   stereo model",
                        txt(&a["classification"]),
                        val(&cfg["callbacks_hz"]),
                        val(&cfg["dma_words"])
                    ),
                );
            }
            1 => {
                title(ui, "Interrupt and DMA timeline   /   virtual nanoseconds");
                hint(ui,"Nominal deadline is derived. TX stores are observed writes. Physical visibility and automatic stacking are unknown.");
                let t = num(&r["trace"]["start"]["virtual_ns"]);
                let b = (num(&r["trace"]["end"]["virtual_ns"]) - t).max(1.);
                let (q, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 86.), Sense::hover());
                for (i, k) in ["DMA", "IRQ", "Callback"].iter().enumerate() {
                    let y = q.top() + 14. + 27. * i as f32;
                    label(ui.painter(), pos2(q.left(), y), LEFT, k, 13., DIM);
                    line(
                        ui.painter(),
                        pos2(q.left() + 90., y),
                        pos2(q.right(), y),
                        1.,
                        EDGE,
                    )
                }
                let x = |ns: &Value| {
                    q.left() + 90. + ((num(ns) - t) / b).clamp(0., 1.) * (q.width() - 96.)
                };
                for v in svc {
                    for (k, i, c) in [("boundary_ns", 0., BLUE), ("entry_ns", 1., GOLD)] {
                        if v[k].is_number() {
                            dot(ui.painter(), pos2(x(&v[k]), q.top() + 14. + 27. * i), 3., c)
                        }
                    }
                }
                for v in samples {
                    let y = q.top() + 68.;
                    line(
                        ui.painter(),
                        pos2(x(&v["start_ns"]), y),
                        pos2(x(&v["end_ns"]).max(x(&v["start_ns"]) + 2.), y),
                        6.,
                        TEAL,
                    )
                }
                ScrollArea::vertical().max_height(385.).show_rows(ui,26.,svc.len()+1,|ui,range|for i in range{
 if i==0{ui.monospace("Vector     Boundary       Request        Entry          Exit           Nominal next    TX stores   Ticks");continue}
 let v=&svc[i-1];ui.monospace(format!("{:7}    {:13}  {:13}  {:13}  {:13}  {:13}  {:8}    {}",val(&v["vector"]),val(&v["boundary_ns"]),val(&v["irq_ns"]),val(&v["entry_ns"]),val(&v["exit_ns"]),val(&v["nominal_next_ns"]),val(&v["tx_stores"]),val(&v["ticks"])));
 });
            }
            2 => {
                ui.columns(2, |c| {
                    title(&mut c[0], "Execution phases   /   observed slots");
                    bars(
                        &mut c[0],
                        &super::details::top(&r["phase_slots"]),
                        num(&r["coverage"]["slots"]),
                        10,
                        "count",
                    );
                    title(&mut c[1], "Conditional phase cost   /   ticks");
                    bars(
                        &mut c[1],
                        &super::details::top(&r["phase_modeled_cost"]),
                        num(&r["with_memory"]["cycles"]),
                        10,
                        "count",
                    );
                });
                title(ui, "Wrapper detail   /   symbol attribution");
                for (k, x) in r["wrapper_detail"].as_object().into_iter().flatten() {
                    amount(ui, k, val(x))
                }
                hint(ui,"Overlapping waits and inclusive handler spans cannot be added to these phase totals.");
                for k in ["dependency", "occupancy", "memory_wait", "data_demand"] {
                    amount(ui, k, val(&r["with_memory"][k]))
                }
                for k in [
                    "callback_cpu_unknown",
                    "callback_dma_unknown",
                    "outside_callback_unknown",
                ] {
                    amount(ui, k, val(&r["device_service"][k]))
                }
            }
            _ => {
                if self.frames == 0 {
                    self.frames = n(&cfg["frames"]).clamp(1, 4096) as u32;
                    self.rate = n(&cfg["sample_hz"]).clamp(8000, 192000) as u32;
                    self.mhz = (num(&cfg["core_hz"]) / 1e6).clamp(1., 480.) as u32;
                }
                title(ui, "Arithmetic scenario");
                ui.horizontal(|ui| {
                    for (k, v, max) in [
                        ("Hz", &mut self.rate, 192000),
                        ("frames", &mut self.frames, 4096),
                        ("MHz", &mut self.mhz, 480),
                    ] {
                        ui.add(DragValue::new(v).range(1..=max).suffix(format!(" {k}")));
                    }
                });
                amount(
                    ui,
                    "Nominal budget",
                    format!(
                        "{:.0} ticks",
                        self.frames as f64 * self.mhz as f64 * 1e6 / self.rate.max(1) as f64
                    ),
                );
                hint(ui,"A new block size or clock can change control flow and DSP work. Load and analyze a corresponding build before comparing execution.");
            }
        }
    }
    pub(super) fn advice(&mut self, ui: &mut Ui, r: &Value) {
        tabs(
            ui,
            &mut self.sub,
            &["Recommendations", "Placement", "Compare", "Sensitivity"],
        );
        match self.sub {
            0 => {
                title(ui, "Experiments worth running");
                if items(&r["recommendations"]).is_empty() {
                    hint(ui, "No supported candidate in this window.")
                }
                for x in items(&r["recommendations"]).iter().take(24) {
                    plate(ui, ui.available_width(), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            title(ui, &short(&txt(&x["subject"])));
                            ui.colored_label(TEAL, txt(&x["confidence"]));
                        });
                        ui.label(txt(&x["candidate"]));
                        hint(
                            ui,
                            format!("{}  {}", txt(&x["mechanism"]), txt(&x["constraints"])),
                        );
                        hint(ui, txt(&x["validation"]));
                        ui.horizontal_wrapped(|ui| {
                            if ui.small_button("Inspect memory").clicked() {
                                self.open(2, 2)
                            }
                            if ui.small_button("Compare placement").clicked() {
                                self.open(4, 1);
                                self.source = txt(&x["subject"])
                                    .split('/')
                                    .next_back()
                                    .unwrap_or("")
                                    .to_string();
                            }
                            if ui.small_button("Copy evidence").clicked() {
                                ui.ctx().copy_text(x.to_string())
                            }
                            hint(ui, small(&x["observation"].to_string(), 80));
                        });
                    });
                }
            }
            1 => {
                title(ui, "What if this allocation moved?");
                let sym = items(&r["session"]["symbols"]);
                let candidates = sym
                    .iter()
                    .filter(|x| n(&x["size"]) > 0 && n(&x["address"]) >= 0x20000000)
                    .collect::<Vec<_>>();
                if self.source.is_empty() {
                    if let Some(x) = candidates
                        .iter()
                        .find(|x| x["name"] == "history")
                        .or_else(|| candidates.first())
                    {
                        self.source = txt(&x["name"])
                    }
                }
                let opts = [
                    ("DTCM", 0x20000000u64, 128u64 << 10),
                    ("AXI SRAM", 0x24040000, 256 << 10),
                    ("SRAM2", 0x30020000, 128 << 10),
                ];
                ui.horizontal_wrapped(|ui| {
                    ComboBox::from_id_salt("alloc")
                        .selected_text(small(&self.source, 36))
                        .show_ui(ui, |ui| {
                            for x in &candidates {
                                let name = txt(&x["name"]);
                                ui.selectable_value(
                                    &mut self.source,
                                    name.clone(),
                                    small(&name, 50),
                                );
                            }
                        });
                    choose(ui, "dest", &mut self.dest, &["DTCM", "AXI SRAM", "SRAM2"]);
                });
                let Some(x) = candidates.iter().find(|x| x["name"] == self.source) else {
                    hint(
                        ui,
                        "Select a sized data symbol. Stripped images may have none.",
                    );
                    return;
                };
                let (_, base, cap) = opts[self.dest];
                let size = n(&x["size"]);
                let from = n(&x["address"]);
                kpis(
                    ui,
                    &[
                        ("Current address", format!("{from:#010x}")),
                        ("Destination", format!("{base:#010x}")),
                        ("Space required", format!("{size} B")),
                        ("Available span", bytes(cap as f32)),
                    ],
                );
                let overlap = |a: u64, b: u64, c: u64, d: u64| {
                    a < c.saturating_add(d) && c < a.saturating_add(b)
                };
                let occupied = items(&r["trace"]["firmware"]["segments"]).iter().any(|s| {
                    overlap(
                        base,
                        size,
                        u64::from_str_radix(txt(&s["vma"]).trim_start_matches("0x"), 16)
                            .unwrap_or(0),
                        n(&s["memory_bytes"]),
                    )
                });
                let dma = items(&r["dma"]["inferred_examples"])
                    .iter()
                    .any(|v| overlap(from, size, n(&v["memory"]), n(&v["width"])));
                let observed = r["traffic"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .any(|(_, v)| {
                        overlap(
                            base,
                            size,
                            n(&v["start"]),
                            n(&v["last_byte"]).saturating_sub(n(&v["start"])) + 1,
                        )
                    });
                let reason = if size > cap {
                    "Insufficient capacity"
                } else if dma {
                    "DMA-owned data cannot move here"
                } else if occupied || observed {
                    "ELF reservation or observed address range overlaps"
                } else if from % 4 != 0 {
                    "Check alignment before relocation"
                } else {
                    ""
                };
                if !reason.is_empty() {
                    ui.colored_label(GOLD, reason);
                }
                hint(ui,"Availability uncertain. Check heap, descending stack, DMA access, MPU attributes and startup copy or zero tables. Destination must stay clear of live data. A rebuild is required to confirm placement.");
                hint(ui,"This reclassifies addresses on the same path. DTCM direct service may cost more than a modeled cache hit. Source files remain untouched.");
                if ui
                    .add_enabled(reason.is_empty(), Button::new("Evaluate relocation"))
                    .clicked()
                {
                    let mut p = r["scenario"].clone();
                    p["relocate"] = json!({"symbol":self.source,"to":base});
                    self.replay(ui.ctx(), p)
                }
            }
            2 => {
                ui.horizontal_wrapped(|ui| {
                    title(ui, "Paired analysis");
                    if ui.button("Choose report…").clicked() {
                        self.file("Compare report")
                    }
                    if ui.button("From history").clicked() {
                        self.start(Work::List, ui.ctx())
                    }
                });
                let Some(v) = self.other.clone() else {
                    hint(ui,"Open a saved report or evaluate a placement or model alternative. Capture changed compiler flags separately.");
                    return;
                };
                let b = v.data.as_ref();
                let diff = check_pair(r, b);
                if diff.is_empty() {
                    ui.colored_label(
                        TEAL,
                        if b["scenario"]["relocate"].is_object() {
                            "Hypothetical relocation   /   rebuild required"
                        } else {
                            "Matched recorded work   /   estimates remain conditional"
                        },
                    );
                } else {
                    ui.colored_label(
                        GOLD,
                        format!("Incompatible or uncertain   ·   {}", diff.join(", ")),
                    );
                }
                Grid::new("compare-grid")
                    .min_col_width(214.)
                    .striped(true)
                    .show(ui, |ui| {
                        for s in ["Metric", "Baseline", "Alternative"] {
                            ui.strong(s);
                        }
                        ui.end_row();
                        for (k, p) in [
                            ("Firmware", "/firmware"),
                            ("Board", "/board"),
                            ("Observed slots", "/coverage/slots"),
                            ("Window ticks", "/with_memory/cycles"),
                            ("Mean callback", "/callback/conditional_cycles/mean"),
                            ("Peak callback", "/callback/conditional_cycles/max"),
                            ("Instruction misses", "/cache/instruction/misses"),
                            ("Data misses", "/cache/data/misses"),
                            ("SDRAM traffic (B)", "/traffic/CPU~1SDRAM/bytes"),
                            ("SDRAM ticks", "/paths/D~1SDRAM/service"),
                            ("Device unknowns", "/device_service/total_unknown"),
                            ("PCM hash", "/trace/pcm_sha256"),
                            ("Relocation", "/scenario/relocate"),
                            ("Timing evidence", "/timing_evidence/title"),
                        ] {
                            ui.label(k);
                            for data in [r, b] {
                                let x = data.pointer(p).unwrap_or(&Value::Null);
                                ui.monospace(if x.is_number() {
                                    val(x)
                                } else {
                                    small(&txt(x), 35)
                                })
                                .on_hover_text(txt(x));
                            }
                            ui.end_row();
                        }
                    });
                ui.columns(2, |c| {
                    for (i, z) in [r, b].iter().enumerate() {
                        let bytes: u64 = items(&z["trace"]["firmware"]["segments"])
                            .iter()
                            .map(|s| n(&s["memory_bytes"]))
                            .fold(0, u64::saturating_add);
                        amount(&mut c[i], "Load segment memory", format!("{bytes} B"));
                        bars(
                            &mut c[i],
                            items(&z["functions"]),
                            num(&z["coverage"]["slots"]),
                            5,
                            "count",
                        );
                    }
                });
            }
            _ => {
                title(ui, "Sensitivity   /   whole-window effect");
                self.sensitivity(ui, r, false)
            }
        }
    }
}
