use super::*;
use std::f32::consts::PI;
pub(super) fn gauge(ui: &mut Ui, demand: Option<f32>, used: f32, total: f32, d: f32) {
    let (r, h) = ui.allocate_exact_size(vec2(d, d * 0.86), Sense::hover());
    let p = ui.painter_at(r);
    let c = r.center_top() + vec2(0., d * 0.465);
    let at = |t: f32, s: f32| c + Vec2::angled(PI * (0.775 + 1.45 * t)) * s * d;
    let scale = demand
        .filter(|x| *x > 1.)
        .map(|x| (x * 2.).ceil() / 2.)
        .unwrap_or(1.);
    let color = if demand.is_some_and(|x| x > 1.) {
        RED
    } else {
        GOLD
    };
    let arc = |t: f32, col: Color32, w: f32| {
        p.add(Shape::line(
            (0..=160).map(|i| at(t * i as f32 / 160., 0.397)).collect(),
            Stroke::new(w, col),
        ));
    };
    arc(1., STRONG, 10.);
    for i in 0..=60 {
        let t = i as f32 / 60.;
        line(
            &p,
            at(t, 0.432),
            at(t, if i % 5 == 0 { 0.461 } else { 0.448 }),
            if i % 5 == 0 { 1.5 } else { 1. },
            if i % 5 == 0 { DIM } else { STRONG },
        )
    }
    if let Some(x) = demand {
        arc(x / scale, color, 10.);
        dot(&p, at(x / scale, 0.397), 5., color);
    }
    line(&p, at(1. / scale, 0.362), at(1. / scale, 0.431), 2., GOLD);
    for i in 0..=4 {
        let t = i as f32 / 4.;
        mono(
            &p,
            at(t, 0.322),
            MID,
            format!("{:.0}", t * 100. * scale),
            12.,
            DIM,
        )
    }
    let text = demand.map(pct).unwrap_or_else(|| "—".into());
    label(
        &p,
        c - vec2(0., d * 0.029),
        MID,
        &text,
        (d * 0.17).min(57.).min(d * 0.85 / text.len() as f32),
        if demand.is_some() { FG } else { DIM },
    );
    label(&p, c + vec2(0., d * 0.104), MID, "Modeled peak", 14., DIM);
    if demand.is_some() {
        mono(
            &p,
            c + vec2(0., d * 0.304),
            MID,
            format!("{used:.0} / {total:.0} ticks"),
            13.,
            FG,
        )
    }
    h.on_hover_text("Highest complete callback divided by the nominal budget. Amber mark = 100%. Unpriced peripheral waits and exceptional work can change this estimate.");
}
fn mark(ui: &mut Ui, r: Rect, k: &str, s: &str, c: Color32) {
    let p = ui.painter_at(r);
    label(&p, r.left_top() + vec2(0., 9.), LEFT, k, 13., DIM);
    mono(&p, r.left_bottom() - vec2(0., 13.), LEFT, s, 19., c)
}
pub(super) fn kpis(ui: &mut Ui, data: &[(&str, String)]) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 49.), Sense::hover());
    let w = r.width() / data.len() as f32;
    for (i, (k, s)) in data.iter().enumerate() {
        mark(
            ui,
            Rect::from_min_size(r.min + vec2(i as f32 * w, 0.), vec2(w, 49.)),
            k,
            s,
            FG,
        )
    }
}
pub(super) fn bars(
    ui: &mut Ui,
    rows: &[Value],
    total: f32,
    max: usize,
    unit: &str,
) -> Option<String> {
    let mut selected = None;
    for x in rows.iter().take(max) {
        let s = txt(&x["name"]);
        let q = num(&x[unit]) / total.max(1.);
        let (r, h) = ui.allocate_exact_size(vec2(ui.available_width(), 35.), Sense::click());
        let p = ui.painter_at(r);
        if h.hovered() {
            fill(&p, r, 3, SOFT)
        }
        let a = r.left_top() + vec2(0., 10.);
        let pl = ui.painter_at(Rect::from_min_max(r.min, r.max - vec2(153., 0.)));
        label(
            &pl,
            a,
            LEFT,
            small(&short(&s), ((r.width() - 149.) / 7.5).max(5.) as usize),
            14.,
            FG,
        );
        mono(
            &p,
            r.right_top() + vec2(0., 10.),
            RIGHT,
            format!("{}    {:>6}", val(&x[unit]), pct(q)),
            14.,
            DIM,
        );
        bar(
            &p,
            Rect::from_min_size(r.left_bottom() - vec2(0., 7.), vec2(r.width(), 4.)),
            q,
            TEAL,
        );
        if h.on_hover_text(&s).clicked() {
            selected = Some(s)
        }
    }
    selected
}
impl Analyzer {
    pub(super) fn chart(&mut self, ui: &mut Ui, r: &Value, h: f32) {
        let a = items(&r["callback"]["samples"]);
        let stats = &r["callback"]["conditional_cycles"];
        let budget = num(&r["configuration"]["cycle_budget"]);
        let peak = num(&stats["max"]);
        let priced = r["eligibility"]["cost"]["available"] == true && peak > 0.;
        let unit = if priced {
            "modeled ticks"
        } else {
            "observed slots"
        };
        ui.horizontal_wrapped(|ui| {
            title(ui, "Callback timeline");
            hint(ui, format!("{} complete   ·   {unit}", a.len()));
            if priced {
                ui.colored_label(BLUE, "Mean");
                ui.colored_label(DIM, "Median");
            }
            if self.range.1 > 0 && ui.small_button("Reset zoom").clicked() {
                self.range = (0, 0)
            }
        });
        if a.is_empty() {
            hint(ui,"No completed callbacks in this window. Inspect execution or capture a longer interval.");
            return;
        }
        let (l, end) = if self.range.1 <= self.range.0 || self.range.1 > a.len() {
            (0, a.len())
        } else {
            self.range
        };
        let len = end - l;
        let key = if priced { "modeled" } else { "slots" };
        let max = a.iter().map(|x| num(&x[key])).fold(1., f32::max);
        let (rect, res) =
            ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click_and_drag());
        let p = ui.painter_at(rect);
        let plot = Rect::from_min_max(rect.min + vec2(0., 18.), rect.max - vec2(62., 22.));
        let y = |v: f32| plot.bottom() - v / max * plot.height();
        for i in 0..=3 {
            let v = max * i as f32 / 3.;
            line(
                &p,
                pos2(plot.left(), y(v)),
                pos2(plot.right(), y(v)),
                1.,
                EDGE,
            );
            mono(
                &p,
                pos2(plot.right() + 7., y(v)),
                LEFT,
                format!("{v:.0}"),
                12.,
                DIM,
            )
        }
        let dx = plot.width() / len as f32;
        let pick = |x: f32| l + (((x - plot.left()) / dx).max(0.) as usize).min(len - 1);
        let hov = res.hover_pos().map(|o| pick(o.x));
        if let Some(j) = hov {
            let z = ui.input(|i| i.raw_scroll_delta.y);
            if z.abs() > 0.1 {
                let span = if z > 0. {
                    (len / 2).max(1)
                } else {
                    (len * 2).min(a.len())
                };
                let lo = j.saturating_sub(span / 2).min(a.len() - span);
                self.range = (lo, lo + span);
                ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
            }
            res.clone().on_hover_text(format!(
                "Callback {}   ·   {} {unit}\n{} observed slots   ·   {} nominal budget",
                j + 1,
                val(&a[j][key]),
                val(&a[j]["slots"]),
                a[j]["conditional_utilization"]
                    .as_f64()
                    .map(|v| pct(v as f32))
                    .unwrap_or_else(|| "—".into())
            ));
            if res.clicked() {
                self.selected = j
            }
        }
        if res.drag_started() {
            if let Some(x) = res.interact_pointer_pos() {
                self.start_drag = pick(x.x)
            }
        }
        if res.drag_stopped() {
            if let Some(x) = res.interact_pointer_pos() {
                let j = pick(x.x);
                self.range = (self.start_drag.min(j), self.start_drag.max(j) + 1)
            }
        }
        if let (Some(x), Some(o)) = (
            res.interact_pointer_pos(),
            ui.input(|i| i.pointer.press_origin()),
        ) {
            if res.dragged() {
                fill(
                    &p,
                    Rect::from_two_pos(pos2(x.x, plot.top()), pos2(o.x, plot.bottom())),
                    0,
                    TEAL.gamma_multiply(0.15),
                );
            }
            if res.drag_stopped() {
                self.range = (pick(o.x.min(x.x)), pick(o.x.max(x.x)) + 1)
            }
        }
        let step = (len as f32 / plot.width().max(1.)).ceil().max(1.) as usize;
        for j in (l..end).step_by(step) {
            let x = plot.left() + (j - l) as f32 * dx + dx * 0.5;
            let value = a[j..(j + step).min(end)]
                .iter()
                .map(|v| num(&v[key]))
                .fold(0., f32::max);
            let w = (dx * 0.63).clamp(1., 46.);
            let color = if priced && budget > 0. && value > budget {
                RED
            } else if self.selected == j || hov == Some(j) {
                BLUE
            } else {
                rgb(0x41658e)
            };
            fill(
                &p,
                Rect::from_min_max(pos2(x - w / 2., y(value)), pos2(x + w / 2., plot.bottom())),
                2,
                color,
            );
            if (j - l) % ((len / 10).max(1)) == 0 {
                mono(&p, pos2(x, plot.bottom() + 13.), MID, j + 1, 12., DIM)
            }
        }
        if priced {
            for (v, c) in [
                (num(&stats["mean"]), BLUE),
                (num(&stats["median"]), DIM),
                (budget, GOLD),
            ] {
                if v > 0. && v <= max {
                    line(
                        &p,
                        pos2(plot.left(), y(v)),
                        pos2(plot.right(), y(v)),
                        1.4,
                        c,
                    )
                }
            }
            if budget > max {
                label(
                    &p,
                    plot.left_top() - vec2(0., 12.),
                    LEFT,
                    format!("↑  Budget {budget:.0} ticks  ·  above scale"),
                    12.,
                    GOLD,
                );
            }
        }
        ui.horizontal_wrapped(|ui| {
            hint(
                ui,
                format!(
                    "Selected  #{}   ·   {} {unit}",
                    self.selected + 1,
                    val(&a[self.selected.min(a.len() - 1)][key])
                ),
            );
            if n(&r["callback"]["partial"]) > 0 {
                ui.colored_label(
                    GOLD,
                    format!("{} partial excluded", r["callback"]["partial"]),
                );
            }
            if step > 1 {
                hint(ui, "Peaks per pixel")
            }
        });
    }
    pub(super) fn overview(&mut self, ui: &mut Ui, r: &Value, current: bool) {
        let stats = &r["callback"]["conditional_cycles"];
        let b = num(&r["configuration"]["cycle_budget"]);
        let peak = num(&stats["max"]);
        let evidence = &r["timing_evidence"];
        let ratio = evidence["modeled_peak_fraction"]
            .as_f64()
            .filter(|_| current && evidence["state"] == "complete")
            .map(|v| v as f32);
        let width = ui.available_width();
        let w = (width * 0.32).clamp(300., 440.).min(width);
        let compact = ui.ctx().content_rect().height() < 800.;
        let d = (w - 50.).min(if ui.ctx().content_rect().height() < 620. {
            196.
        } else if compact {
            228.
        } else {
            292.
        });
        ui.horizontal_top(|ui| {
            plate(ui, w, |ui| {
                title(ui, "Modeled processing demand");
                ui.colored_label(GOLD, RichText::new(txt(&evidence["title"])).strong());
                ui.vertical_centered(|ui| gauge(ui, ratio, peak, b, d));
                hint(ui, txt(&evidence["reason"]));
                if ui.small_button("Inspect assumptions  ›").clicked() {
                    self.drawer = 2;
                }
            });
            plate(ui, ui.available_width(), |ui| {
                self.chart(ui, r, d * 0.86 - 45.);
                ui.separator();
                kpis(
                    ui,
                    &[
                        ("Mean", val(&stats["mean"])),
                        ("Median", val(&stats["median"])),
                        ("Peak", val(&stats["max"])),
                        (
                            "Block",
                            format!("{} fr", val(&r["configuration"]["frames"])),
                        ),
                    ],
                );
            });
        });
        ui.add_space(3.);
        ui.columns(2, |cols| {
            plate(&mut cols[0], (width - 8.) / 2., |ui| {
                ui.horizontal(|ui| {
                    title(ui, "Function hotspots");
                    if ui.small_button("Explore  ›").clicked() {
                        self.open(1, 0)
                    }
                });
                hint(
                    ui,
                    format!(
                        "Share of {} observed slots   /   whole window",
                        val(&r["coverage"]["slots"])
                    ),
                );
                if let Some(k) = bars(
                    ui,
                    items(&r["functions"]),
                    num(&r["coverage"]["slots"]),
                    if compact { 3 } else { 4 },
                    "count",
                ) {
                    self.fn_sel = k;
                    self.open(1, 0)
                }
            });
            plate(&mut cols[1], (width - 8.) / 2., |ui| {
                title(ui, "Where to look next");
                let mut count = 0;
                for (i, x) in items(&r["recommendations"]).iter().take(3).enumerate() {
                    let s = short(&txt(&x["subject"]));
                    let candidate = txt(&x["candidate"]);
                    let mut text = eframe::egui::text::LayoutJob::default();
                    text.append(
                        &format!("{}  ›\n", small(&s, 36)),
                        0.,
                        TextFormat::simple(FontId::proportional(14.), TEAL),
                    );
                    text.append(
                        &candidate,
                        0.,
                        TextFormat::simple(FontId::proportional(13.), FG),
                    );
                    let detail = ui
                        .push_id(i, |ui| {
                            ui.add(Label::new(text).wrap().sense(Sense::click()))
                        })
                        .inner;
                    if detail.on_hover_text(txt(&x["mechanism"])).clicked() {
                        self.open(4, 0);
                        self.ix = i;
                    }
                    count += 1;
                }
                if count == 0 {
                    hint(ui, "No specific optimization supported by this capture.")
                }
            });
        });
        hint(ui, "Experimental fixed-path model. The callback excludes parts of interrupt and DMA service.");
    }
}
