//! State-aware performance instrument. The existing trace explorer remains a
//! separate mode so that its assumptions cannot leak into the calibrated view.
use super::*;
use contract::Series;
pub(super) const VIEWS: [&str; 6] = [
    "Overview",
    "Timeline",
    "Hotspots",
    "Execution",
    "Memory & Cache",
    "Optimization",
];
pub(super) struct Workspace {
    pub legacy: bool,
    pub unit: usize,
    pub axis: usize,
    pub budget: u32,
    pub observe: u32,
    pub samples: u32,
    pub seed: u32,
    pub startup: bool,
    pub duration: u32,
    pub scope: usize,
    pub page: usize,
    pub pane: usize,
    pub inspect: usize,
    pub range: Option<(usize, usize)>,
    pub selected: usize,
    pub anchor: usize,
    pub window: Option<(usize, usize)>,
    pub pinned: Option<usize>,
    pub search: String,
    pub order: usize,
    pub reverse: bool,
    pub focus: usize,
    pub stack: String,
}
impl Default for Workspace {
    fn default() -> Self {
        Self {
            legacy: false,
            unit: 0,
            axis: 0,
            budget: 32,
            observe: 2400,
            samples: 12,
            seed: 0,
            startup: true,
            duration: 5000,
            scope: 0,
            page: 0,
            pane: 0,
            inspect: 0,
            range: None,
            selected: 0,
            anchor: 0,
            window: None,
            pinned: None,
            search: String::new(),
            order: 0,
            reverse: false,
            focus: 0,
            stack: String::new(),
        }
    }
}
pub(super) fn current(r: &Value, hash: &str, board: &str, panel: &Value, input: &str) -> bool {
    r["firmware"] == hash
        && r["board"] == board
        && r["desktop"]["panel"] == *panel
        && r["desktop"]["input"] == input
}
pub(super) fn qualified(m: &Value) -> bool {
    m["available"] == true && m["deadline_classification"] != "Insufficient evidence"
}
/// Require at least five positions in the upper tail. Older M30.1 reports
/// predate the explicit support list and use the same observation threshold.
pub(super) fn supported(m: &Value, k: &str) -> bool {
    let p = match k {
        "p50" => 50,
        "p90" => 90,
        "p95" => 95,
        "p99" => 99,
        _ => return true,
    };
    n(&m["observed_callbacks"]) * (100 - p) >= 500
        && (!m["percentile_support"].is_array()
            || items(&m["percentile_support"]).iter().any(|x| n(x) == p))
}
pub(super) fn tone(m: &Value) -> Color32 {
    match m["deadline_classification"].as_str() {
        Some("Likely overload") => RED,
        Some("Near deadline" | "Insufficient evidence") => GOLD,
        _ => TEAL,
    }
}
pub(super) fn cost(v: f32, m: &Value, unit: usize) -> String {
    match unit {
        1 => format!("{v:.0} cyc"),
        2 => pct(v / num(&m["period"])),
        _ => format!("{:.1} µs", v * 1e6 / num(&m["core_hz"])),
    }
}
pub(super) fn symbol(v: &Value) -> String {
    if let Some(name) = v["display"]
        .as_str()
        .filter(|s| !s.is_empty() && *s != "??")
    {
        return name.split('(').next().unwrap_or(name).to_owned();
    }
    v["name"]
        .as_str()
        .filter(|s| !s.is_empty() && *s != "?")
        .map(short)
        .unwrap_or_else(|| addr(&v["pc"]))
}
pub(super) fn addr(x: &Value) -> String {
    x.as_u64()
        .map(|v| format!("0x{v:08x}"))
        .unwrap_or_else(|| txt(x))
}
fn arc(p: &Painter, c: Pos2, r: f32, t: f32, end: f32, w: f32, color: Color32) {
    if end <= t {
        return;
    }
    p.add(Shape::line(
        (0..=110)
            .map(|i| c + dir(t + (end - t) * i as f32 / 110.) * r)
            .collect(),
        Stroke::new(w, color),
    ));
}
fn dir(t: f32) -> Vec2 {
    Vec2::angled(std::f32::consts::PI * (0.77 + 1.46 * t))
}
fn dial(ui: &mut Ui, m: &Value, d: f32) {
    let (r, resp) = ui.allocate_exact_size(vec2(d, d * 0.86), Sense::hover());
    let p = ui.painter_at(r);
    let c = r.center_top() + vec2(0., d * 0.466);
    let budget = num(&m["period"]);
    let q = &m["quantiles"];
    let band = &m["prediction_intervals"];
    let value = num(&q["p50"]) / budget;
    let scale = ((num(&q["max"]).max(num(&band[1])) / budget) * 4.)
        .ceil()
        .max(4.)
        / 4.;
    let at = |t: f32, s: f32| c + dir(t) * d * s;
    arc(&p, c, d * 0.387, 0., 1., 11., STRONG);
    for i in 0..=60 {
        let t = i as f32 / 60.;
        let major = i % 5 == 0;
        line(
            &p,
            at(t, 0.428),
            at(t, if major { 0.455 } else { 0.442 }),
            1.,
            if major { DIM } else { STRONG },
        );
    }
    let ink = tone(m);
    arc(&p, c, d * 0.387, 0., value / scale, 11., ink);
    dot(&p, at(value / scale, 0.387), 5.5, ink);
    arc(
        &p,
        c,
        d * 0.333,
        num(&band[0]) / budget / scale,
        num(&band[1]) / budget / scale,
        5.,
        ink.gamma_multiply(0.65),
    );
    for (t, lo, hi, width, col) in [
        (1., 0.35, 0.46, 2., GOLD),
        (num(&q["p95"]) / budget, 0.345, 0.407, 3., FG),
        (num(&q["max"]) / budget, 0.414, 0.46, 2., TEAL),
    ] {
        if col != FG || supported(m, "p95") {
            line(&p, at(t / scale, lo), at(t / scale, hi), width, col);
        }
    }
    let s = pct(value);
    label(
        &p,
        c - vec2(0., d * 0.036),
        MID,
        &s,
        (d * 0.183).min(d * 0.85 / s.len() as f32),
        FG,
    );
    label(&p, c + vec2(0., d * 0.094), MID, "Typical demand", 14., DIM);
    mono(
        &p,
        c + vec2(0., d * 0.295),
        MID,
        cost(num(&q["p50"]), m, 0),
        16.,
        ink,
    );
    resp.widget_info(|| {
        WidgetInfo::labeled(
            WidgetType::Label,
            true,
            format!("Typical {} demand {s}", txt(&m["execution_scope"])),
        )
    });
    resp.on_hover_text(format!("Median arc   ·   P95 white tick   ·   Peak outer tick\nInner band is an empirical estimate for the median.\nAmber tick marks the deadline. Full scale {}",pct(scale)));
}
pub(super) fn limitations(ui: &mut Ui, m: &Value, open: bool) {
    CollapsingHeader::new("Evidence & limitations").default_open(open).show(ui,|ui|{
        if m["available"]==true {
            ui.label(RichText::new(format!("{} · {} · Estimated from emulated paths",txt(&m["model_version"]),txt(&m["hardware_profile"]))).color(DIM));
            let confidence=if qualified(m) { "Experimental confidence · observed inputs only" } else { "Insufficient evidence for deadline headroom" };
            ui.label(RichText::new(confidence).color(GOLD));
        }
        for s in items(&m["unsupported_features"]).iter().chain(items(&m["evidence_limitations"])) {
            ui.label(RichText::new(txt(s)).color(DIM));
        }
        if qualified(m){hint(ui,"Experimental offline model. The median band does not bound individual callbacks or unseen paths. Verify the final build on the target.")}
    });
}
pub(super) fn unavailable(ui: &mut Ui, m: &Value, stale: bool) {
    ui.add_space(26.);
    plate(ui, ui.available_width(), |ui| {
        ui.heading(RichText::new("Insufficient timing evidence").color(GOLD));
        if stale {
            ui.label("The captured firmware, board, input or wiring differs from the active project. Analyze again to estimate this configuration.");
        } else {
            ui.label("No supported deadline estimate for this capture. Check the limits and selected hardware profile.");
        }
        limitations(ui, m, true);
    });
}
impl Workspace {
    pub fn reset_run(&mut self) {
        self.page = 0;
        self.pane = 0;
        self.inspect = 0;
        self.range = None;
        self.window = None;
        self.selected = 0;
        self.anchor = 0;
        self.pinned = None;
        self.search.clear();
        self.focus = 0;
        self.stack.clear();
    }
    pub fn diagnostic(&mut self, ui: &mut Ui, m: &Value, series: &Series) {
        ui.heading(RichText::new("Insufficient timing evidence").color(GOLD));
        ui.label("Deadline screening is unavailable. The sampled software paths still support diagnostics.");
        let q = &m["quantiles"];
        plate(ui, ui.available_width(), |ui| {
            title(ui, &format!("Modeled {} paths", txt(&m["execution_scope"])));
            plots::kpis(
                ui,
                &[
                    ("Median cycles", val(&q["p50"])),
                    (
                        "P95 cycles",
                        if supported(m, "p95") {
                            val(&q["p95"])
                        } else {
                            "—".into()
                        },
                    ),
                    ("Peak cycles", val(&q["max"])),
                    ("Observed", val(&m["observed_callbacks"])),
                    ("Samples", val(&m["sampled_callbacks"])),
                    ("States", items(&m["execution_states"]).len().to_string()),
                ],
            );
        });
        if let Some(s) = items(&m["evidence_limitations"]).first() {
            hint(ui, txt(s));
        }
        limitations(ui, m, false);
        self.plot(ui, m, series, true);
        title(ui, "Top hotspots");
        self.ranking(ui, m, true);
    }
    pub fn overview(&mut self, ui: &mut Ui, m: &Value, series: &Series) {
        let q = &m["quantiles"];
        let period = num(&m["period"]);
        let b = &m["prediction_intervals"];
        let w = ui.available_width();
        let short = ui.ctx().content_rect().height() <= 810.;
        let d = (w * 0.28).clamp(191., if short { 213. } else { 285. });
        let ink = tone(m);
        let scope = if m["execution_scope"] == "service" {
            "service"
        } else {
            "callback"
        };
        ui.horizontal_wrapped(|ui| {
            ui.heading(format!("Estimated {scope} demand"));
            ui.colored_label(
                ink,
                RichText::new(txt(&m["deadline_classification"]))
                    .strong()
                    .size(16.),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                choose(
                    ui,
                    "units",
                    &mut self.unit,
                    &["Microseconds", "Cycles", "Percentage"],
                );
            });
        });
        ui.add_space(4.);
        plate(ui, w, |ui| {
            ui.horizontal_top(|ui| {
                dial(ui, m, d);
                ui.add_space(if w > 980. { 18. } else { 2. });
                let detail = w > 1230.;
                ui.spacing_mut().item_spacing.x = if w > 980. { 48. } else { 25. };
                ui.columns(if detail { 3 } else { 2 }, |cols| {
                    for c in cols.iter_mut() {
                        c.spacing_mut().item_spacing = vec2(8., if short { 4. } else { 8. });
                    }
                    let [left, right, extra @ ..] = cols else {
                        return;
                    };
                    if let Some(ui) = extra.first_mut() {
                        section(ui, "Demand distribution");
                        let peak = num(&q["max"]).max(period);
                        for (key, title) in [
                            ("mean", "Mean"),
                            ("p50", "Median"),
                            ("p90", "P90"),
                            ("p95", "P95"),
                            ("p99", "P99"),
                            ("max", "Peak"),
                        ] {
                            let x = num(&q[key]);
                            let (r, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 20.),
                                Sense::hover(),
                            );
                            label(ui.painter(), r.left_center(), LEFT, title, 13., DIM);
                            if !supported(m, key) {
                                label(
                                    ui.painter(),
                                    r.right_center(),
                                    RIGHT,
                                    "Too few blocks",
                                    13.,
                                    DIM,
                                );
                                continue;
                            }
                            bar(
                                ui.painter(),
                                Rect::from_min_max(
                                    r.left_center() + vec2(60., -2.5),
                                    r.right_center() - vec2(91., -2.5),
                                ),
                                x / peak,
                                if key == "max" { ink } else { rgb(0x598a89) },
                            );
                            mono(
                                ui.painter(),
                                r.right_center(),
                                RIGHT,
                                pct(x / period),
                                13.,
                                FG,
                            );
                        }
                    }
                    section(left, "Timing");
                    let v = num(&q["p50"]);
                    for (k, x, col) in [
                        ("Typical  ·  P50", v, ink),
                        ("P95", num(&q["p95"]), FG),
                        ("Peak", num(&q["max"]), FG),
                        ("Deadline", period, FG),
                        ("Typical margin", period - v, ink),
                    ] {
                        row(
                            left,
                            k,
                            if k == "P95" && !supported(m, "p95") {
                                "Too few blocks".into()
                            } else {
                                cost(x, m, self.unit)
                            },
                            col,
                        );
                    }
                    let per = v / num(&m["block_size"]);
                    row(left, "Cycles / sample", format!("{per:.1}"), DIM);
                    section(right, "Analysis coverage");
                    row(right, "Callbacks", val(&m["observed_callbacks"]), FG);
                    row(right, "Detailed samples", val(&m["sampled_callbacks"]), FG);
                    row(
                        right,
                        "Execution states",
                        items(&m["execution_states"]).len(),
                        FG,
                    );
                    row(
                        right,
                        "Sampled directly",
                        pct(num(&m["sampled_callbacks"]) / num(&m["observed_callbacks"])),
                        TEAL,
                    );
                    row(
                        right,
                        "Pattern",
                        if items(&m["execution_states"]).len() == 1
                            && n(&m["distinct_signatures"]) == 1
                        {
                            "Single state".into()
                        } else if m["nonstationary"] == true {
                            "Changing".into()
                        } else if m["period_blocks"].is_number() {
                            format!("{} blocks", m["period_blocks"])
                        } else {
                            "Unresolved".into()
                        },
                        DIM,
                    );
                    row(
                        right,
                        "Audio",
                        format!(
                            "{:.1} kHz × {}",
                            num(&m["sample_rate"]) / 1000.,
                            m["block_size"]
                        ),
                        DIM,
                    );
                });
            });
        });
        ui.horizontal_wrapped(|ui| {
            hint(
                ui,
                format!(
                    "Median band   {} – {}      ·      P95  {}      ·      Peak  {}",
                    cost(num(&b[0]), m, self.unit),
                    cost(num(&b[1]), m, self.unit),
                    if supported(m, "p95") {
                        pct(num(&q["p95"]) / period)
                    } else {
                        "—".into()
                    },
                    pct(num(&q["max"]) / period)
                ),
            );
            if !items(&m["unsupported_features"]).is_empty() {
                ui.colored_label(
                    GOLD,
                    format!(
                        "{} unsupported features",
                        items(&m["unsupported_features"]).len()
                    ),
                );
            }
            limitations(ui, m, false);
        });
        self.plot(ui, m, series, true);
        ui.add_space(if short { 0. } else { 8. });
        ui.spacing_mut().item_spacing.x = 42.;
        ui.columns(2, |cols| {
            let [left, right] = cols else { return };
            left.spacing_mut().item_spacing.x = 8.;
            right.spacing_mut().item_spacing.x = 8.;
            left.horizontal(|ui| {
                title(ui, "Top hotspots");
                if ui.small_button("Inspect all  ›").clicked() {
                    self.page = 2;
                    self.pane = 0
                }
            });
            self.ranking(left, m, true);
            right.horizontal(|ui| {
                title(ui, "Optimization opportunities");
                if ui.small_button("Review  ›").clicked() {
                    self.page = 5;
                    self.pane = 0;
                }
            });
            let ideas = items(&m["optimization_candidates"]);
            if ideas.is_empty() {
                hint(
                    right,
                    "No supported change identified. Compare another build to test a hypothesis.",
                );
            }
            for x in ideas.iter().take(2) {
                right.label(inspection::idea(m, x));
            }
            hint(
                right,
                "Investigation only. Confirm with a rebuild and target measurements.",
            );
        });
    }
}
