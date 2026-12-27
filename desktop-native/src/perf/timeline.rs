use super::*;
use contract::Series;
use workspace::{cost, Workspace};

impl Workspace {
    pub fn jump(&mut self, i: usize) {
        self.selected = i;
        self.range = None;
        if self.window.is_some_and(|(a, b)| i < a || i > b) {
            self.window = None;
        }
    }
    fn zoom(&mut self, len: usize, f: f32) {
        let (a, b) = self.window.unwrap_or((0, len - 1));
        let count = (((b + 1 - a) as f32 * f).round() as usize).clamp(1, len);
        let left = self
            .selected
            .min(len - 1)
            .saturating_sub(count / 2)
            .min(len - count);
        self.window = Some((left, left + count - 1))
    }
    pub fn plot(&mut self, ui: &mut Ui, m: &Value, s: &Series, compact: bool) {
        let rows = &s.points;
        let len = rows.len();
        self.selected = self.selected.min(len - 1);
        if !compact {
            ui.horizontal_wrapped(|ui| {
                choose(
                    ui,
                    "time-base",
                    &mut self.axis,
                    &["Callback", "Virtual time", "Audio sample"],
                );
                if ui.button("−").on_hover_text("Zoom out").clicked() {
                    self.zoom(len, 2.)
                }
                if ui
                    .button("+")
                    .on_hover_text("Zoom in on selection")
                    .clicked()
                {
                    self.zoom(len, 0.5)
                }
                if ui
                    .add_enabled(self.range.is_some(), Button::new("Fit selection"))
                    .clicked()
                {
                    self.window = self.range
                }
                if ui.button("Fit all").clicked() {
                    self.window = None
                }
                if let Some((a, b)) = self.window {
                    let span = b - a;
                    let mut v = a;
                    if ui
                        .add(
                            Slider::new(&mut v, 0..=len - span - 1)
                                .show_value(false)
                                .text("Pan"),
                        )
                        .changed()
                    {
                        self.window = Some((v, v + span));
                    }
                }
            });
        }
        let (begin, end) = if compact {
            (0, len - 1)
        } else {
            self.window.unwrap_or((0, len - 1))
        };
        let span = end + 1 - begin;
        let period = num(&m["period"]);
        let maximum = num(&m["quantiles"]["max"]) / period;
        let magnified = maximum < 0.60;
        let top = if magnified {
            maximum * 1.35
        } else {
            maximum.max(1.) * 1.11
        };
        let scale = if compact { 0 } else { self.axis };
        let position = |i: usize| match scale {
            1 => format!("{:.2} ms", i as f32 * period * 1e3 / num(&m["core_hz"])),
            2 => format!("{} frames", i as u64 * n(&m["block_size"])),
            _ => format!("#{}", i + 1),
        };
        ui.horizontal_wrapped(|ui| {
            title(
                ui,
                if m["execution_scope"] == "service" {
                    "Service demand"
                } else {
                    "Callback demand"
                },
            );
            ui.colored_label(TEAL, "●  Analyzed");
            hint(ui, "Bars   State estimates     /     Strip   State changes");
            if magnified {
                ui.colored_label(GOLD, "↑ 100% deadline above scale");
            }
            if compact && ui.small_button("Explore timeline  ›").clicked() {
                self.page = 1;
                self.pane = 0
            }
        });
        let h = if compact {
            if ui.ctx().content_rect().height() <= 810. {
                98.
            } else {
                156.
            }
        } else {
            202.
        };
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click_and_drag());
        let p = ui.painter_at(rect);
        fill(&p, rect, 6, BAR);
        let r = Rect::from_min_max(rect.min + vec2(12., 6.), rect.max - vec2(70., 30.));
        let dx = r.width() / span as f32;
        let x = |i: usize| r.left() + dx * ((i as isize - begin as isize) as f32 + 0.5);
        let y = |v: f32| r.bottom() - r.height() * (v / top).clamp(0., 1.);
        let ticks = if magnified {
            [(0., STRONG), (maximum / 2., EDGE), (maximum, STRONG)]
        } else {
            [(0., STRONG), (0.5, EDGE), (1., GOLD)]
        };
        for (v, c) in ticks {
            let y = y(v);
            line(&p, pos2(r.left(), y), pos2(r.right(), y), 1., c);
            mono(
                &p,
                pos2(r.right() + 10., y),
                LEFT,
                if !magnified {
                    format!("{:.0}%", v * 100.)
                } else if maximum < 0.01 {
                    format!("{:.2}%", v * 100.)
                } else {
                    pct(v)
                },
                12.,
                if v == 1. { GOLD } else { DIM },
            );
        }
        let index = |pos: Pos2| begin + (((pos.x - r.left()) / dx).floor() as usize).min(span - 1);
        if response.drag_started() {
            self.anchor = ui
                .input(|i| i.pointer.press_origin())
                .map(index)
                .unwrap_or(begin)
        }
        if let Some(at) = response.interact_pointer_pos() {
            let i = index(at);
            if response.dragged() || response.drag_stopped() {
                self.range = Some((self.anchor.min(i), self.anchor.max(i)));
                self.selected = i;
            } else if response.clicked() {
                self.jump(i);
            }
        }
        if response.has_focus() {
            if ui.input(|i| i.key_pressed(Key::ArrowLeft)) {
                self.jump(self.selected.saturating_sub(1))
            }
            if ui.input(|i| i.key_pressed(Key::ArrowRight)) {
                self.jump((self.selected + 1).min(len - 1))
            }
        }
        if let Some((a, b)) = self.range.filter(|(a, b)| *b >= begin && *a <= end) {
            fill(
                &p,
                Rect::from_min_max(
                    pos2(x(a.max(begin)) - dx / 2., r.top()),
                    pos2(x(b.min(end)) + dx / 2., r.bottom()),
                ),
                2,
                Color32::from_rgba_unmultiplied(47, 125, 121, 75),
            );
        }
        // Preserve each pixel bucket's peak and every detailed sample. Draw bars
        // rather than connecting sparse detailed observations with a line.
        let stride = span.div_ceil((r.width() / 2.).max(1.) as usize);
        for (j, chunk) in rows[begin..=end].chunks(stride).enumerate() {
            let i = begin + j * stride;
            let peak = chunk.iter().map(|v| v.2 as f32).fold(0., f32::max) / period;
            let a = x(i) - dx * 0.5;
            let b = a + dx * chunk.len() as f32;
            let selected = self
                .range
                .is_some_and(|(start, end)| start < i + chunk.len() && end >= i);
            let col = if peak >= 1. {
                RED
            } else if peak >= 0.85 {
                GOLD
            } else if selected {
                TEAL
            } else {
                rgb(0x486e72)
            };
            fill(
                &p,
                Rect::from_min_max(
                    pos2(a, y(peak).min(r.bottom() - 1.)),
                    pos2((b - 0.65).max(a + 0.7), r.bottom()),
                ),
                0,
                col,
            );
            let state = chunk[0].0;
            let transition =
                chunk.iter().any(|pt| pt.0 != state) || (i > 0 && rows[i - 1].0 != state);
            fill(
                &p,
                Rect::from_min_max(pos2(a, r.bottom() + 3.), pos2(b, r.bottom() + 6.)),
                0,
                if transition {
                    FG
                } else if state % 2 == 0 {
                    STRONG
                } else {
                    rgb(0x487369)
                },
            );
        }
        for (i, t) in rows
            .iter()
            .enumerate()
            .take(end + 1)
            .skip(begin)
            .filter(|(_, v)| v.3 == 1)
        {
            dot(&p, pos2(x(i), y(t.2 as f32 / period)), 3., TEAL)
        }
        let mark = response.hover_pos().map(index).unwrap_or(self.selected);
        if (begin..=end).contains(&mark) {
            line(
                &p,
                pos2(x(mark), r.top()),
                pos2(x(mark), r.bottom() + 7.),
                1.,
                FG,
            );
        }
        for (i, align, px) in [(begin, LEFT, r.left()), (end, RIGHT, r.right())] {
            mono(&p, pos2(px, r.bottom() + 18.), align, position(i), 12., DIM);
        }
        let v = rows[mark];
        response.widget_info(|| {
            WidgetInfo::labeled(WidgetType::Button, true, "Select callback with arrow keys")
        });
        response.on_hover_text(format!(
            "{}   ·   State {}   ·   {}   ·   {}\nClick to inspect or drag a range",
            position(mark),
            v.0,
            pct(v.2 as f32 / period),
            if v.3 == 1 {
                "Analyzed"
            } else {
                "Reconstructed"
            }
        ));
        if let Some((a, b)) = self.range {
            let interval = &rows[a..=b];
            let mean = interval.iter().map(|v| v.2).sum::<f64>() / interval.len() as f64;
            let peak = interval.iter().map(|v| v.2).fold(0., f64::max);
            ui.horizontal_wrapped(|ui| {
                ui.label(format!(
                    "#{} – #{}    ·    {} callbacks    ·    Mean {}    ·    Peak {}",
                    a + 1,
                    b + 1,
                    interval.len(),
                    cost(mean as f32, m, self.unit),
                    cost(peak as f32, m, self.unit)
                ));
                if ui.small_button("Clear range").clicked() {
                    self.range = None;
                }
            });
        }
    }
    pub fn timeline(&mut self, ui: &mut Ui, m: &Value, s: &Series) {
        let len = s.points.len();
        ui.horizontal_wrapped(|ui| {
            for (name, i) in [
                (
                    if m["startup"] == true {
                        "Startup"
                    } else {
                        "First callback"
                    },
                    0,
                ),
                ("Highest estimate", s.peak),
                ("Rarest state", s.rare),
            ] {
                if ui.button(name).clicked() {
                    self.jump(i);
                    self.zoom(len, 0.3);
                }
            }
            if ui
                .add_enabled(s.warning.is_some(), Button::new("First over deadline"))
                .clicked()
            {
                self.jump(s.warning.unwrap())
            }
            if ui.button("Compare selected").clicked() {
                self.pinned = Some(self.selected.min(len - 1));
            }
            if ui.button("States").clicked() {
                self.pane = 1;
            }
            if ui.button("Selection").clicked() {
                self.pane = 0;
            }
        });
        self.plot(ui, m, s, false);
        if self.pane == 1 {
            title(ui, "Execution states");
            hint(ui,"Select a state to inspect its first callback. Timing is reconstructed from representative paths.");
            let states = items(&m["execution_states"]);
            ScrollArea::vertical()
                .id_salt("states")
                .max_height(420.)
                .show_rows(ui, 26., states.len() + 1, |ui, range| {
                    for i in range {
                        let (r, h) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 26.), Sense::click());
                        let fields = if i == 0 {
                            [
                                "State",
                                "Frequency",
                                "Observed",
                                "Sampled",
                                "Mean cycles",
                                "Peak cycles",
                                "First",
                                "Last",
                            ]
                            .map(String::from)
                        } else {
                            let x = &states[i - 1];
                            if h.hovered() || x["id"] == s.points[self.selected].0 {
                                fill(ui.painter(), r, 3, SOFT)
                            }
                            if h.clicked() {
                                self.jump(n(&x["first"]) as usize);
                                self.pane = 0;
                            }
                            [
                                val(&x["id"]),
                                pct(num(&x["count"]) / len as f32),
                                val(&x["count"]),
                                val(&x["samples"]),
                                val(&x["cycles"]),
                                val(&x["peak"]),
                                (n(&x["first"]) + 1).to_string(),
                                (n(&x["last"]) + 1).to_string(),
                            ]
                        };
                        let edges = [0., 0.08, 0.21, 0.34, 0.46, 0.62, 0.79, 0.89, 1.];
                        let mut clipped = false;
                        for (j, v) in fields.iter().enumerate() {
                            let width = r.width() * (edges[j + 1] - edges[j]) - 10.;
                            let text = fitted(ui.painter(), v, FontId::proportional(13.), width);
                            clipped |= text != *v;
                            label(
                                ui.painter(),
                                r.left_center() + vec2(6. + r.width() * edges[j], 0.),
                                LEFT,
                                text,
                                13.,
                                if i == 0 { DIM } else { FG },
                            )
                        }
                        if clipped {
                            h.on_hover_text(fields.join(" · "));
                        }
                    }
                });
            return;
        }
        ui.horizontal_wrapped(|ui| {
            let mut i = self.selected + 1;
            if ui
                .add(DragValue::new(&mut i).range(1..=len).prefix("Callback #"))
                .changed()
            {
                self.jump(i - 1)
            }
            if let Some(j) = self.pinned {
                if ui.button(format!("Unpin #{}", j + 1)).clicked() {
                    self.pinned = None;
                }
            }
            if ui.button("Inspect function sample  ›").clicked() {
                self.page = 2;
                self.pane = 0;
            }
        });
        ui.columns(2,|cols|{
            for (ui,i) in cols.iter_mut().zip([Some(self.selected),self.pinned]){
                if let Some(i)=i{
                    let v=s.points[i];
                    plate(ui,ui.available_width(),|ui|{
                        title(ui,&format!("Callback #{}    ·    State {}",i+1,v.0));
                        row(ui,"Basis",if v.3==1{"Detailed path"}else{"State estimate"},TEAL);
                        amount(ui,"Duration",cost(v.2 as f32,m,0));
                        amount(ui,"Cycles",format!("{:.0}",v.2));
                        amount(ui,"Instructions",v.1);
                        if let Some(sig)=items(&m["signatures"]).get(i){amount(ui,"Path",small(&txt(sig),20));}
                    });
                }else{
                    section(ui,"Observation window");
                    amount(ui,"P50 band",format!("{} – {} cyc",val(&m["prediction_intervals"][0]),val(&m["prediction_intervals"][1])));
                    amount(ui,"Interrupts",val(&m["interrupts"]));
                    amount(ui,"Startup included",txt(&m["startup"]));
                    hint(ui,"Pin a callback to compare it with another. Virtual time uses the nominal audio period.");
                }
            }
        });
        hint(ui,"Individual error bounds, DMA and control events are unavailable. Hotspots and cache statistics describe the sample, not every reconstructed callback.");
    }
}
