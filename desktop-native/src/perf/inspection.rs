//! Inspect representative-path costs independently from the separate stack capture.
use super::*;
use workspace::{addr, cost, symbol, Workspace};
fn numeric(v: &Value) -> Option<u64> {
    v.as_u64()
        .or_else(|| u64::from_str_radix(v.as_str()?.trim_start_matches("0x"), 16).ok())
}
fn region(x: &Value) -> &'static str {
    match numeric(x) {
        Some(0..=0xffff) => "ITCM",
        Some(0x08000000..=0x081fffff) => "Internal flash",
        Some(0x20000000..=0x2001ffff) => "DTCM",
        Some(0x24000000..=0x2407ffff) => "AXI SRAM",
        Some(0x30000000..=0x3001ffff) => "SRAM1",
        Some(0x30020000..=0x3003ffff) => "SRAM2",
        Some(0x30040000..=0x30047fff) => "SRAM3",
        Some(0x38000000..=0x3800ffff) => "SRAM4",
        Some(0xc0000000..=0xc3ffffff) => "SDRAM",
        _ => "Unknown region",
    }
}
fn clipped(p: &Painter, r: Rect, w: f32, t: impl ToString, col: Color32) {
    let painter = p.with_clip_rect(Rect::from_min_size(r.min, vec2(w, r.height())));
    label(&painter, r.left_center() + vec2(7., 0.), LEFT, t, 14., col);
}
pub(super) fn idea(m: &Value, x: &Value) -> String {
    let peak = n(&m["peak_index"]);
    let mut s = txt(x).replace(
        &format!("Inspect callback index {peak}."),
        &format!("Inspect callback #{}.", peak + 1),
    );
    for f in items(&m["hotspots"]) {
        if let Some(name) = f["name"].as_str().filter(|s| s.starts_with("_Z")) {
            s = s.replace(name, &symbol(f))
        }
    }
    s
}
impl Workspace {
    pub fn ranking(&mut self, ui: &mut Ui, m: &Value, compact: bool) {
        let total = num(&m["quantiles"]["mean"]);
        let mut rows = items(&m["hotspots"]).iter().enumerate().collect::<Vec<_>>();
        if !compact {
            let query = self.search.to_lowercase();
            rows.retain(|(_, x)| {
                format!("{} {} {}", symbol(x), txt(&x["name"]), addr(&x["pc"]))
                    .to_lowercase()
                    .contains(&query)
            });
            rows.sort_by(|(_, a), (_, b)| match self.order {
                1 => num(&b["instructions"]).total_cmp(&num(&a["instructions"])),
                2 => symbol(a).cmp(&symbol(b)),
                3 => numeric(&a["pc"]).cmp(&numeric(&b["pc"])),
                _ => num(&b["cycles"]).total_cmp(&num(&a["cycles"])),
            });
            if self.reverse {
                rows.reverse()
            }
        } else {
            rows.truncate(5)
        }
        if rows.is_empty() {
            hint(ui, "No matching functions in this sample.");
            return;
        }
        let render = |ui: &mut Ui, range: std::ops::Range<usize>| {
            for j in range {
                let (i, x) = rows[j];
                let share = num(&x["cycles"]) / total;
                let (r, h) = ui.allocate_exact_size(
                    vec2(ui.available_width(), if compact { 22. } else { 30. }),
                    Sense::click(),
                );
                let p = ui.painter();
                if h.hovered() || h.has_focus() || !compact && i == self.focus {
                    fill(p, r, 4, SOFT)
                }
                let w = r.width();
                let a = r.left_center();
                let name_w = if compact { w * 0.43 } else { w * 0.33 };
                clipped(p, r, name_w, symbol(x), FG);
                if !compact {
                    mono(p, a + vec2(w * 0.35, 0.), LEFT, addr(&x["pc"]), 13., DIM);
                    mono(
                        p,
                        a + vec2(w * 0.61, 0.),
                        RIGHT,
                        val(&x["instructions"]),
                        13.,
                        FG,
                    );
                }
                let end = if compact { w - 70. } else { w * 0.75 };
                let bar_left = if compact { name_w + 3. } else { end + 8. };
                let bar_right = if compact {
                    (end - 65.).max(bar_left)
                } else {
                    w - 72.
                };
                mono(p, a + vec2(end, 0.), RIGHT, val(&x["cycles"]), 12., FG);
                if bar_right - bar_left > 12. {
                    bar(
                        p,
                        Rect::from_center_size(
                            a + vec2((bar_left + bar_right) / 2., 0.),
                            vec2(bar_right - bar_left, 5.),
                        ),
                        share,
                        TEAL,
                    );
                }
                mono(
                    p,
                    r.right_center() - vec2(4., 0.),
                    RIGHT,
                    pct(share),
                    12.,
                    TEAL,
                );
                h.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, symbol(x)));
                if h.on_hover_text(format!(
                    "{}    ·    {}\n{} estimated exclusive cycles per callback",
                    txt(&x["name"]),
                    addr(&x["pc"]),
                    val(&x["cycles"])
                ))
                .clicked()
                {
                    self.focus = i;
                    self.page = 2;
                    self.pane = 0;
                    if compact {
                        self.search.clear();
                    }
                }
            }
        };
        let mut render = render;
        if compact {
            render(ui, 0..rows.len());
            hint(ui, "Exclusive cycles   /   share of estimated mean");
        } else {
            ScrollArea::vertical()
                .id_salt("ranked-samples")
                .max_height(490.)
                .show_rows(ui, 30., rows.len(), render);
        }
    }
    pub fn hotspots(&mut self, ui: &mut Ui, m: &Value, profile: &Value, can_run: bool) -> bool {
        let mut run = false;
        tabs(
            ui,
            &mut self.pane,
            &["Function costs", "Call tree & flame graph"],
        );
        if self.pane == 1 {
            ui.horizontal_wrapped(|ui|{
                if ui.add_enabled(can_run,Button::new("Capture stack profile")).clicked(){run=true;}
                hint(ui,"Separate 240 ms boot with reset pins   ·   Approximate instruction attribution");
            });
            if profile.is_null() {
                hint(
                    ui,
                    "Capture the stack profile to inspect callers and callees.",
                );
                return run;
            }
            crate::inspect::flame(ui, &profile["folded"]);
            let functions = items(&profile["cpu"]["functions"]);
            if self.stack.is_empty() && !functions.is_empty() {
                let callback = &profile["cpu"]["callback_address"];
                let root = functions
                    .iter()
                    .find(|f| callback.is_u64() && f["address"] == *callback)
                    .unwrap_or(&functions[0]);
                self.stack = txt(&root["name"]);
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("Focus");
                ComboBox::from_id_salt("call-root")
                    .selected_text(small(&self.stack, 55))
                    .show_ui(ui, |ui| {
                        for f in functions.iter().take(512) {
                            ui.selectable_value(
                                &mut self.stack,
                                txt(&f["name"]),
                                small(&txt(&f["name"]), 80),
                            );
                        }
                    });
                if let Some(f) = functions.iter().find(|f| f["name"] == self.stack) {
                    ui.monospace(format!(
                        "{} direct calls    {} entry visits    {} instructions",
                        f["calls"], f["entry_visits"], f["instructions"]
                    ));
                }
            });
            let root = self.stack.clone();
            ui.columns(2, |cols| {
                section(&mut cols[0], "Callees");
                self.edges(&mut cols[0], profile, &root, "caller", "callee");
                section(&mut cols[1], "Callers");
                self.edges(&mut cols[1], profile, &root, "callee", "caller");
            });
            hint(ui,"Click a frame to focus its subtree. Each edge counts resolved calls from this separate capture. Per-invocation and inclusive calibrated cycles are unavailable.");
            return run;
        }
        ui.horizontal_wrapped(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.search)
                    .desired_width(224.)
                    .char_limit(150)
                    .hint_text("Find symbol or address"),
            );
            ui.label("Sort");
            choose(
                ui,
                "order30",
                &mut self.order,
                &["Cycles", "Instructions", "Function", "Address"],
            );
            ui.checkbox(&mut self.reverse, "Reverse");
        });
        if let Some(f) = items(&m["hotspots"]).get(self.focus) {
            plate(ui, ui.available_width(), |ui| {
                ui.horizontal_wrapped(|ui| {
                    title(ui, &small(&symbol(f), 48));
                    ui.monospace(addr(&f["pc"]));
                    ui.label(region(&f["pc"]));
                    if let Some(line) = f["source"].as_str() {
                        ui.label(line);
                    }
                    if ui.button("Copy symbol").clicked() {
                        ui.ctx().copy_text(txt(&f["name"]))
                    }
                    if let Some(i) = items(&m["steps"])
                        .iter()
                        .position(|s| numeric(&s["pc"]) == numeric(&f["pc"]))
                    {
                        if ui.button("Pipeline  ›").clicked() {
                            self.page = 3;
                            self.pane = 0;
                            self.inspect = i
                        }
                    }
                });
                plots::kpis(
                    ui,
                    &[
                        ("Exclusive cycles", val(&f["cycles"])),
                        ("Instructions", val(&f["instructions"])),
                        (
                            "Share of mean",
                            pct(num(&f["cycles"]) / num(&m["quantiles"]["mean"])),
                        ),
                        ("Estimated time", cost(num(&f["cycles"]), m, 0)),
                    ],
                );
                hint(ui,"Approximate exclusive costs per callback, weighted by path frequency. Overlapping instructions share elapsed time. Call nesting requires a stack profile.");
            });
        }
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 23.), Sense::hover());
        for (name, pos, align) in [
            ("Function", 0.01, LEFT),
            ("Address", 0.35, LEFT),
            ("Instructions", 0.61, RIGHT),
            ("Cycles", 0.75, RIGHT),
            ("Share", 0.98, RIGHT),
        ] {
            label(
                ui.painter(),
                r.left_center() + vec2(pos * r.width(), 0.),
                align,
                name,
                13.,
                DIM,
            );
        }
        self.ranking(ui, m, false);
        run
    }
    fn edges(&mut self, ui: &mut Ui, profile: &Value, root: &str, key: &str, other: &str) {
        let mut found = false;
        for v in items(&profile["cpu"]["calls"])
            .iter()
            .filter(|c| c[key] == root)
            .take(48)
        {
            found = true;
            let name = txt(&v[other]);
            if ui
                .button(format!("{}    × {}", small(&name, 38), v["calls"]))
                .on_hover_text(format!("{}  ·  {}", addr(&v["site"]), name))
                .clicked()
            {
                self.stack = name;
            }
        }
        if !found {
            hint(ui, "No resolved direct calls.")
        }
    }
    pub fn execution(&mut self, ui: &mut Ui, m: &Value) {
        let steps = items(&m["steps"]);
        if steps.is_empty() {
            hint(ui, "No decoded instructions for this report.");
            return;
        }
        tabs(
            ui,
            &mut self.pane,
            &["Modeled pipeline", "Annotated disassembly", "Unit mix"],
        );
        self.inspect = self.inspect.min(steps.len() - 1);
        let step = &steps[self.inspect];
        ui.horizontal_wrapped(|ui| {
            title(
                ui,
                &format!(
                    "Modeled execution   /   Callback #{}",
                    n(&m["peak_index"]) + 1
                ),
            );
            hint(
                ui,
                format!(
                    "First {} operations   ·   Highest analyzed path",
                    steps.len()
                ),
            );
            if ui.button("‹").clicked() {
                self.inspect = self.inspect.saturating_sub(1)
            }
            if ui.button("›").clicked() {
                self.inspect = (self.inspect + 1).min(steps.len() - 1)
            }
        });
        plate(ui, ui.available_width(), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.monospace(addr(&step["pc"]));
                ui.colored_label(TEAL, RichText::new(txt(&step["op"])).monospace().size(16.));
                ui.label(txt(&step["unit"]));
                if let Some(name) = step["display"].as_str().filter(|s| *s != "??") {
                    ui.label(small(name, 37)).on_hover_text(name);
                }
                if let Some(line) = step["source"].as_str() {
                    ui.label(line);
                }
                hint(ui, region(&step["pc"]));
                if step["pair"] == true {
                    ui.label("Dual issue");
                }
                if ui.button("Copy").clicked() {
                    ui.ctx()
                        .copy_text(format!("{}  {}", addr(&step["pc"]), txt(&step["op"])))
                }
            });
            plots::kpis(
                ui,
                &[
                    ("Issue", val(&step["issue"])),
                    ("Done", val(&step["done"])),
                    ("Unit busy", val(&step["busy"])),
                    ("Wait", val(&step["wait"])),
                    ("Fetch", val(&step["mem"])),
                    ("Data", val(&step["data"])),
                    ("Branch", val(&step["branch"])),
                ],
            );
            let cause = if n(&step["data"]) + n(&step["mem"]) > 0 {
                "Memory service adds latency"
            } else if n(&step["branch"]) > 0 {
                "Branch redirection delays the next issue"
            } else if n(&step["wait"]) > 0 && n(&step["issue"]) == n(&step["bound"]) {
                "Waiting for a register or address dependency"
            } else if n(&step["wait"]) > 0 {
                "Waiting for scheduling or memory ordering"
            } else {
                "No extra issue delay"
            };
            hint(
                ui,
                format!(
                    "{cause}   ·   Dependency ready at cycle {}   ·   Overlapping stages",
                    step["bound"]
                ),
            );
        });
        if self.pane == 2 {
            use std::collections::BTreeMap;
            let mut mix = BTreeMap::new();
            for v in steps {
                *mix.entry(txt(&v["unit"])).or_insert(0usize) += 1
            }
            title(ui, "Instruction count by modeled unit");
            for (k, count) in mix {
                row(ui, &k, count, FG);
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 5.), Sense::hover());
                bar(ui.painter(), r, count as f32 / steps.len() as f32, TEAL)
            }
            hint(ui,"Unit occupancy overlaps. Categories are instruction counts and cannot be summed as cycle costs.");
            return;
        }
        let assembly = self.pane == 1;
        let mut counts = std::collections::BTreeMap::new();
        for x in steps {
            *counts.entry(txt(&x["pc"])).or_insert(0usize) += 1
        }
        if assembly {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.), Sense::hover());
            for (x, name) in [
                (0.01, "Address   /   Assembly"),
                (0.40, "Unit"),
                (0.54, "Hits"),
                (0.65, "Latency"),
                (0.76, "Wait"),
                (0.86, "Code region"),
            ] {
                label(
                    ui.painter(),
                    r.left_center() + vec2(x * r.width(), 0.),
                    LEFT,
                    name,
                    13.,
                    DIM,
                );
            }
        } else {
            hint(ui,"Teal   Unit occupancy     ·     White   Completion     ·     Amber   Wait or fetch     ·     Double dot   Dual issue     ·     Red   Branch");
        }
        let cycle = n(&step["issue"]);
        let first = cycle.saturating_sub(10) as f32;
        ScrollArea::vertical()
            .id_salt(("pipeline30", assembly))
            .max_height(520.)
            .show_rows(ui, 24., steps.len(), |ui, range| {
                for i in range {
                    let x = &steps[i];
                    let (r, h) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 24.), Sense::click());
                    let w = r.width();
                    let a = r.left_center();
                    let p = ui.painter();
                    if self.inspect == i || h.hovered() {
                        fill(p, r, 3, rgb(0x203b3b));
                    }
                    let op = format!("{}   {}", addr(&x["pc"]), txt(&x["op"]));
                    clipped(
                        p,
                        r,
                        w * 0.39,
                        &op,
                        if i == self.inspect { TEAL } else { FG },
                    );
                    mono(p, a + vec2(w * 0.4, 0.), LEFT, txt(&x["unit"]), 12., DIM);
                    if assembly {
                        for (offset, value) in [
                            (0.54, counts[&txt(&x["pc"])].to_string()),
                            (
                                0.65,
                                n(&x["done"]).saturating_sub(n(&x["issue"])).to_string(),
                            ),
                            (0.76, val(&x["wait"])),
                            (0.86, region(&x["pc"]).to_string()),
                        ] {
                            mono(p, a + vec2(w * offset, 0.), LEFT, value, 12., FG);
                        }
                    } else {
                        mono(p, a + vec2(w * 0.54, 0.), RIGHT, val(&x["issue"]), 12., DIM);
                        let strip = Rect::from_min_max(pos2(r.left() + w * 0.56, r.top()), r.max);
                        let p = ui.painter_at(strip);
                        let at = |v: f32| {
                            strip.left_center() + vec2((v - first) * strip.width() / 40., 0.)
                        };
                        for j in 0..8 {
                            let c = at(first + 5. * j as f32);
                            line(&p, c - vec2(0., 12.), c + vec2(0., 12.), 1., EDGE);
                        }
                        let t = num(&x["issue"]);
                        line(
                            &p,
                            at(t - num(&x["wait"]) - num(&x["mem"])),
                            at(t),
                            3.,
                            GOLD,
                        );
                        line(&p, at(t), at(t + num(&x["busy"])), 7., TEAL);
                        line(&p, at(t), at(num(&x["done"])), 1., FG);
                        dot(&p, at(num(&x["done"])), 2., FG);
                        if n(&x["branch"]) > 0 {
                            let y = vec2(0., 5.);
                            line(&p, at(t) + y, at(t + num(&x["branch"])) + y, 2., RED);
                        }
                        if x["pair"] == true {
                            for d in [-6., 6.] {
                                dot(&p, at(t) + vec2(0., d), 2., TEAL)
                            }
                        }
                    }
                    if h.on_hover_text(format!(
                        "{op}\nIssue {}   ·   Done {}   ·   Wait {}",
                        x["issue"], x["done"], x["wait"]
                    ))
                    .clicked()
                    {
                        self.inspect = i;
                    }
                }
            });
    }
    pub fn memory(&mut self, ui: &mut Ui, r: &Value) -> Option<usize> {
        let m = &r["m30"]["memory_statistics"];
        let mut go = None;
        ui.horizontal_wrapped(|ui| {
            title(ui, "Modeled cache behavior");
            if ui.button("Open Memory  ›").clicked() {
                go = Some(3);
            }
        });
        plate(ui, ui.available_width(), |ui| {
            plots::kpis(
                ui,
                &[
                    ("I-cache misses", val(&m["i_misses"])),
                    ("D-cache misses", val(&m["d_misses"])),
                    ("Writebacks", val(&m["writebacks"])),
                    ("Cold cycles", val(&m["cold"])),
                    ("Warm cycles", val(&m["warm"])),
                ],
            );
            hint(ui,"Rounded estimates per representative callback. Warm replay approximates history. The cold–warm difference includes pipeline effects.");
        });
        ui.add_space(10.);
        title(ui, "Memory traffic");
        hint(ui,"Original trace window   ·   CPU data and modeled fetch traffic   ·   Service ticks are separate from calibrated timing");
        ui.colored_label(
            GOLD,
            "SDRAM is emulated. Startup and refresh remain unverified on hardware, so external access timing is unavailable.",
        );
        for k in [
            "Region", "ITCM", "DTCM", "Flash", "AXI", "SRAM1", "SRAM2", "SRAM3", "SRAM4", "SDRAM",
        ] {
            let d = &r["traffic"][format!("CPU/{k}")];
            let fields = if k == "Region" {
                [
                    "Region",
                    "Reads",
                    "Writes",
                    "CPU bytes",
                    "Fetch bytes",
                    "DMA bytes",
                    "Data ticks",
                ]
                .map(String::from)
            } else {
                [
                    match k {
                        "AXI" => "AXI SRAM",
                        "Flash" => "Internal flash",
                        _ => k,
                    }
                    .into(),
                    val(&d["reads"]),
                    val(&d["writes"]),
                    val(&d["bytes"]),
                    val(&r["paths"][format!("I/{k}")]["bytes"]),
                    val(&r["paths"][format!("DMA1/{k}")]["bytes"]),
                    val(&r["paths"][format!("D/{k}")]["service"]),
                ]
            };
            let (q, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.), Sense::hover());
            if k == "Region" {
                fill(ui.painter(), q, 3, BAR)
            }
            for (i, v) in fields.iter().enumerate() {
                label(
                    ui.painter(),
                    q.left_center() + vec2(8. + q.width() * i as f32 / 7., 0.),
                    LEFT,
                    v,
                    13.,
                    if k == "Region" {
                        DIM
                    } else if k == "SDRAM" {
                        GOLD
                    } else {
                        FG
                    },
                );
            }
        }
        hint(ui,"A dash means the report lacks that event. Inspect set activity and cache assumptions under Tools → Original trace explorer.");
        go
    }
}

impl Analyzer {
    pub(super) fn optimization(&mut self, ui: &mut Ui, record: &Record) {
        let m = &record.data["m30"];
        tabs(ui, &mut self.ws.pane, &["Investigations", "Compare builds"]);
        if self.ws.pane == 1 {
            ui.horizontal_wrapped(|ui| {
                title(ui, "Firmware A   /   Firmware B");
                if ui.button("Open second report…").clicked() {
                    self.file("Compare report")
                }
                if self.other.is_some() && ui.button("Clear comparison").clicked() {
                    self.other = None;
                }
            });
            hint(ui,"Analyze each build, export both reports, then open the other here. Values refer to the recorded builds and inputs.");
            let Some(other) = self.other.as_ref() else {
                return;
            };
            let b = &other.data["m30"];
            if m["available"] != true || b["available"] != true {
                ui.colored_label(GOLD, "Both reports need compatible state-aware analyses.");
                return;
            }
            let mismatch = [
                "sample_rate",
                "block_size",
                "execution_scope",
                "core_hz",
                "model_version",
                "hardware_profile",
                "observed_callbacks",
                "seed",
                "startup",
                "sampled_callbacks",
                "analyzer_sha256",
            ]
            .into_iter()
            .filter(|k| m[*k] != b[*k])
            .collect::<Vec<_>>();
            if !mismatch.is_empty()
                || record.data["desktop"]["panel"] != other.data["desktop"]["panel"]
                || record.data["session"]["input_sha256"] != other.data["session"]["input_sha256"]
            {
                ui.colored_label(
                    GOLD,
                    format!(
                        "Capture settings or stimuli differ. Check inputs, wiring and {}",
                        if mismatch.is_empty() {
                            "profile".into()
                        } else {
                            mismatch.join(", ")
                        }
                    ),
                );
            }
            ui.columns(2, |cols| {
                build_column(&mut cols[0], record, "A");
                build_column(&mut cols[1], other, "B");
            });
            hint(ui,"Numerical equivalence unavailable from timing reports. Render both builds with identical input and compare the output samples separately.");
            return;
        }
        title(ui, "Experiments to verify");
        hint(ui,"Suggestions require a rebuild and a fresh analysis. No reliable speedup or memory delta is available before retesting.");
        let ideas = items(&m["optimization_candidates"]);
        if ideas.is_empty() {
            hint(ui, "No supported changes identified in the sampled paths.")
        }
        for x in ideas {
            let s = idea(m, x);
            plate(ui, ui.available_width(), |ui| {
                ui.colored_label(TEAL, "Investigation");
                ui.label(&s);
                if s.contains("cache") || s.contains("ITCM") {
                    let mem = &m["memory_statistics"];
                    hint(ui,format!("Working set   ·   Cold {} cyc, warm {} cyc, D-cache misses {}. Check the linker map and access permissions. Keep DMA buffers accessible.",val(&mem["cold"]),val(&mem["warm"]),val(&mem["d_misses"])));
                    if ui.small_button("Inspect cache  ›").clicked() {
                        self.ws.page = 4;
                        self.ws.pane = 0;
                    }
                } else if s.contains("callback") {
                    hint(ui,format!("Peak {} cyc, median {} cyc. Verify that rescheduling work preserves latency and output.",val(&m["quantiles"]["max"]),val(&m["quantiles"]["p50"])));
                    if ui.small_button("Inspect timeline  ›").clicked() {
                        self.ws.page = 1;
                        self.ws.pane = 0;
                        self.ws.jump(n(&m["peak_index"]) as usize);
                    }
                } else if let Some(f) = items(&m["hotspots"]).first() {
                    hint(ui,format!("{}   ·   {} exclusive cycles per callback. Confirm the same path remains dominant over longer input.",symbol(f),val(&f["cycles"])));
                    if ui.small_button("Inspect function  ›").clicked() {
                        self.ws.page = 2;
                        self.ws.pane = 0;
                        self.ws.focus = 0;
                        self.ws.search.clear();
                    }
                }
            });
        }
        workspace::limitations(ui, m, false);
    }
}
fn build_column(ui: &mut Ui, x: &Record, name: &str) {
    let m = &x.data["m30"];
    let q = &m["quantiles"];
    plate(ui, ui.available_width(), |ui| {
        title(ui, &format!("{name}   ·   {}", small(&x.label, 30)));
        hint(ui, small(&txt(&x.data["firmware"]), 24));
        row(
            ui,
            "Deadline screening",
            txt(&m["deadline_classification"]),
            workspace::tone(m),
        );
        for (k, v) in [
            ("Flash image", &m["flash_bytes"]),
            ("SRAM allocated", &m["ram_bytes"]),
        ] {
            amount(
                ui,
                k,
                if v.is_number() {
                    bytes(num(v))
                } else {
                    "—".into()
                },
            );
        }
        for k in ["mean", "p50", "p95", "p99", "max"] {
            amount(
                ui,
                &format!("{} cycles", k.to_uppercase()),
                if workspace::supported(m, k) {
                    val(&q[k])
                } else {
                    "Too few blocks".into()
                },
            );
        }
        if workspace::qualified(m) {
            amount(
                ui,
                "Median margin",
                cost(num(&m["period"]) - num(&q["p50"]), m, 0),
            )
        }
        section(ui, "Exclusive cycles");
        for f in items(&m["hotspots"]).iter().take(5) {
            amount(ui, &small(&symbol(f), 26), val(&f["cycles"]));
        }
    });
}
