//! Cursor follows the presentation owner. Physical routing requires a separate opt-in.
use super::*;
use std::f32::consts::TAU;
type Stereo = [f32; 2];
#[derive(Default)]
pub struct Track {
    pub pcm: Vec<Stereo>,
    levels: Vec<Vec<Stereo>>,
}
impl Track {
    pub fn new(pcm: Vec<Stereo>) -> Self {
        let mut levels = vec![];
        let mut input = &pcm[..];
        for stride in [32, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2] {
            if input.len() < 2 {
                break;
            }
            let next = input
                .chunks(stride)
                .map(|v| {
                    v.iter().fold([0f32; 2], |m, s| {
                        [m[0].max(s[0].abs()), m[1].max(s[1].abs())]
                    })
                })
                .collect::<Vec<_>>();
            levels.push(next);
            input = levels.last().unwrap();
        }
        Self { pcm, levels }
    }
    fn wave(&self, p: &Painter, r: Rect, start: f32, len: f32, c: Color32, gain: f32) {
        let step = len / r.width();
        let (data, s) = if step >= 32. && !self.levels.is_empty() {
            let k = ((step / 32.).log2() as usize).min(self.levels.len() - 1);
            (&self.levels[k], (32 << k) as f32)
        } else {
            (&self.pcm, 1.)
        };
        let mut mesh = Mesh::default();
        mesh.reserve_vertices(r.width() as usize * 8);
        mesh.reserve_triangles(r.width() as usize * 4);
        let from = (start / s) as usize;
        let to = (((start + len) / s).ceil() as usize).min(data.len());
        if from >= to {
            return;
        }
        for ch in 0..2 {
            let y = r.top() + (0.25 + ch as f32 * 0.5) * r.height();
            line(p, pos2(r.left(), y), pos2(r.right(), y), 1., EDGE);
            if step < 1. {
                p.add(Shape::line(
                    (from..to)
                        .map(|i| {
                            pos2(
                                r.left() + (i as f32 - start) / step,
                                y - (data[i][ch] * gain).clamp(-1., 1.) * r.height() * 0.235,
                            )
                        })
                        .collect(),
                    (1.4, c),
                ));
            } else {
                for x in 0..(r.width() as usize) {
                    let i = ((start + step * x as f32) / s) as usize;
                    let end = (((start + step * (x + 1) as f32) / s).ceil() as usize).min(to);
                    if i >= end {
                        continue;
                    }
                    let v = data[i..end].iter().map(|s| s[ch].abs()).fold(0., f32::max);
                    let h = ((v * gain).min(1.) * r.height() * 0.235).max(0.51);
                    mesh.add_colored_rect(
                        Rect::from_min_size(pos2(r.left() + x as f32, y - h), vec2(1., 2. * h)),
                        c,
                    );
                }
            }
        }
        p.add(mesh);
    }
}
#[derive(Default)]
pub struct Audio {
    pub input: Track,
    pub out: Track,
    pub scope: Vec<Stereo>,
    pub play: bool,
    pub cursor: f32,
    zoom: f32,
    pan: f32,
    selection: Option<(f32, f32)>,
    pub source: bool,
    pub hide: bool,
    pub peaks: [f32; 4],
    compact: bool,
    pub focus: usize,
    pub overlay: bool,
    pub gain: bool,
}
pub fn spectrum(s: &[Stereo]) -> [f32; 512] {
    let mut re = [0f32; 1024];
    let mut im = re;
    let n = s.len().min(1024);
    for i in 0..n {
        let v = s[s.len() - n + i];
        re[i.reverse_bits() >> (usize::BITS - 10)] =
            (v[0] + v[1]) * 0.25 * (1. - (TAU * i as f32 / n as f32).cos());
    }
    for level in 1..=10 {
        let stride = 1 << level;
        for i in (0..1024).step_by(stride) {
            for j in 0..stride / 2 {
                let (sn, cs) = (-TAU * j as f32 / stride as f32).sin_cos();
                let a = i + j;
                let b = a + stride / 2;
                let x = cs * re[b] - sn * im[b];
                let y = cs * im[b] + sn * re[b];
                re[b] = re[a] - x;
                im[b] = im[a] - y;
                re[a] += x;
                im[a] += y;
            }
        }
    }
    std::array::from_fn(|i| {
        20. * (re[i].hypot(im[i]) * 4. / n.max(1) as f32)
            .max(1e-6)
            .log10()
    })
}
impl Audio {
    fn data(&self) -> &[Stereo] {
        self.channel(self.source)
    }
    fn channel(&self, source: bool) -> &[Stereo] {
        if !self.scope.is_empty() {
            let n = self.scope.len() / 2;
            return if source {
                &self.scope[..n]
            } else {
                &self.scope[n..]
            };
        }
        let pcm = if source {
            &self.input.pcm
        } else {
            &self.out.pcm
        };
        let i = (self.cursor as usize).min(pcm.len());
        &pcm[i..(i + 1024).min(pcm.len())]
    }
    pub fn scope_ui(&self, ui: &mut Ui, h: f32) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
        self.trace(ui.painter(), r);
    }
    fn trace(&self, p: &Painter, r: Rect) {
        grid(p, r, 8, 4);
        let s = self.data();
        if s.len() < 2 {
            return;
        }
        for (ch, c) in [TEAL, BLUE].into_iter().enumerate() {
            let v = s
                .iter()
                .enumerate()
                .map(|(i, f)| {
                    pos2(
                        r.left() + r.width() * i as f32 / (s.len() - 1) as f32,
                        r.center().y - r.height() * 0.47 * f[ch],
                    )
                })
                .collect();
            p.add(Shape::line(v, (1.5, c)));
        }
    }
    fn fft(&self, p: &Painter, r: Rect) {
        grid(p, r, 10, 4);
        let s = self.data();
        if s.len() < 2 {
            return;
        }
        let spec = spectrum(s);
        let x = |hz: f32| r.left() + r.width() * (hz / 40.).ln() / 600f32.ln();
        let mut path = Vec::with_capacity(511);
        let mut mesh = Mesh::default();
        mesh.reserve_vertices(r.width() as usize * 8);
        mesh.reserve_triangles(r.width() as usize * 4);
        for (i, &db) in spec.iter().enumerate().skip(1) {
            let a = x(i as f32 * 46.875);
            let b = x((i + 1) as f32 * 46.875);
            let y = r.bottom() - ((db + 96.) / 96.).clamp(0., 1.) * r.height();
            path.push(pos2(a, y));
            mesh.add_colored_rect(
                Rect::from_min_max(pos2(a, y), pos2(b, r.bottom())),
                Color32::from_rgba_unmultiplied(119, 156, 245, 39),
            );
        }
        p.add(mesh);
        p.add(Shape::line(path, (1.55, BLUE)));
        for (hz, t) in [
            (100., "100"),
            (500., "500"),
            (1000., "1k"),
            (5000., "5k"),
            (10000., "10k"),
        ] {
            mono(p, pos2(x(hz), r.bottom() + 13.), MID, t, 11., DIM)
        }
        for db in [0, 24, 48, 72, 96] {
            mono(
                p,
                pos2(
                    r.left() + 5.,
                    r.top() + r.height() * db as f32 / 96. + if db == 0 { 9. } else { -8. },
                ),
                LEFT,
                format!("-{db}"),
                10.5,
                DIM,
            )
        }
    }
    fn meters(&mut self, p: &Painter, r: Rect) {
        let h = (r.height() - 26.) / 4.;
        label(
            p,
            r.left_top() + vec2(4., 9.),
            LEFT,
            "Peak   /   dBFS",
            14.,
            FG,
        );
        for i in 0..4 {
            let peak = self
                .channel(i < 2)
                .iter()
                .map(|s| s[i % 2].abs())
                .fold(0., f32::max);
            self.peaks[i] = self.peaks[i].max(peak);
            let db = |v: f32| 20. * v.max(1e-6).log10();
            let norm = |v: f32| ((db(v) + 60.) / 60.).clamp(0., 1.);
            let a = r.left_top() + vec2(4., 26. + (i as f32 + 0.5) * h);
            let ink = if i < 2 { BLUE } else { TEAL };
            mono(p, a, LEFT, ["IN L", "IN R", "OUT L", "OUT R"][i], 11., ink);
            let b = a + vec2(42., -3.);
            for j in 0..28 {
                let x = j as f32 / 28.;
                fill(
                    p,
                    Rect::from_min_size(b + vec2(j as f32 * 3.4, 0.), vec2(2.6, 7.)),
                    1,
                    if x >= norm(peak) {
                        EDGE
                    } else if j >= 26 {
                        GOLD
                    } else {
                        ink
                    },
                );
            }
            let hold = b + vec2(norm(self.peaks[i]) * 95., 0.);
            line(p, hold, hold + vec2(0., 7.), 1.4, FG);
            let clipped = self.peaks[i] >= 1.;
            mono(
                p,
                a + vec2(182., 0.),
                RIGHT,
                if clipped {
                    "CLIP".into()
                } else if peak <= 0.00001 {
                    "—".into()
                } else {
                    format!("{:.1}", db(peak))
                },
                11.,
                if clipped { RED } else { FG },
            );
        }
    }
    fn timeline(&mut self, ui: &mut Ui, h: f32, seek: bool) {
        let (r, resp) =
            ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click_and_drag());
        let p = ui.painter_at(r);
        fill(&p, r, 6, BAR);
        let labels = 117.;
        let boxr = Rect::from_min_max(r.min + vec2(labels, 30.), r.max - vec2(10., 10.));
        let n = self.input.pcm.len().max(self.out.pcm.len()).max(1) as f32;
        self.zoom = self.zoom.clamp(1., 500.);
        let mut len = n / self.zoom;
        if resp.hovered() {
            let (sx, sy) = ui.input(|s| (s.smooth_scroll_delta.x, s.smooth_scroll_delta.y));
            let a = ((ui.ctx().pointer_hover_pos().unwrap_or(r.center()).x - boxr.left())
                / boxr.width())
            .clamp(0., 1.);
            self.zoom = (self.zoom * (sy * 0.004).exp()).clamp(1., 500.);
            self.pan += a * (len - n / self.zoom) - sx * len / boxr.width();
            len = n / self.zoom;
        }
        if resp.dragged_by(PointerButton::Middle) {
            self.pan -= resp.drag_delta().x * len / boxr.width()
        }
        self.pan = self.pan.clamp(0., (n - len).max(0.));
        let index = |x: f32| self.pan + ((x - boxr.left()) / boxr.width()).clamp(0., 1.) * len;
        let x = |f: f32| boxr.left() + boxr.width() * (f - self.pan) / len;
        if let Some(m) = resp.interact_pointer_pos().filter(|_| seek) {
            if resp.clicked() {
                self.cursor = index(m.x);
                self.selection = None
            }
            if resp.dragged_by(PointerButton::Primary) {
                let a = index(ui.input(|s| s.pointer.press_origin().unwrap_or(m)).x);
                let b = index(m.x);
                self.selection = Some((a.min(b), a.max(b)));
                self.cursor = a.min(b);
            }
        }
        for j in 0..10 {
            let f = self.pan + len * j as f32 / 10.;
            mono(
                &p,
                pos2(x(f), r.top() + 15.),
                LEFT,
                format!("{:.3} s", f / 48000.),
                11.,
                DIM,
            )
        }
        for (i, tr) in [&self.input, &self.out].iter().enumerate() {
            let y = if self.overlay {
                boxr.top()
            } else {
                boxr.top() + boxr.height() * i as f32 / 2.
            };
            let lane = Rect::from_min_size(
                pos2(boxr.left(), y),
                vec2(
                    boxr.width(),
                    if self.overlay {
                        boxr.height() - 5.
                    } else {
                        boxr.height() / 2. - 5.
                    },
                ),
            );
            let c = if i == 0 { BLUE } else { TEAL };
            let center = if self.overlay {
                lane.center().y + (i as f32 - 0.5) * 54.
            } else {
                lane.center().y
            };
            if i == 0 || !self.overlay {
                fill(&p, lane, 3, rgb(0x12161b));
                grid(&p, lane, 10, 2);
                for (j, ch) in ["L", "R"].iter().enumerate() {
                    mono(
                        &p,
                        pos2(
                            lane.left() - 13.,
                            lane.top() + (0.25 + 0.5 * j as f32) * lane.height(),
                        ),
                        MID,
                        ch,
                        11.,
                        DIM,
                    );
                }
            }
            label(
                &p,
                pos2(r.left() + 14., center - 9.),
                LEFT,
                if i == 0 { "Input" } else { "Processed" },
                15.,
                c,
            );
            mono(
                &p,
                pos2(r.left() + 14., center + 12.),
                LEFT,
                if i == 0 { "ADC" } else { "DAC" },
                11.,
                DIM,
            );

            if tr.pcm.is_empty() {
                label(
                    &p,
                    lane.center(),
                    MID,
                    "Render the ELF to inspect the DAC track",
                    14.,
                    DIM,
                )
            } else {
                tr.wave(
                    &p,
                    lane,
                    self.pan,
                    len,
                    if self.overlay {
                        c.gamma_multiply(0.74)
                    } else {
                        c
                    },
                    if self.gain { 1.995262 } else { 1. },
                )
            }
        }
        let p = p.with_clip_rect(boxr);
        if let Some((a, b)) = self.selection {
            fill(
                &p,
                Rect::from_min_max(pos2(x(a), boxr.top()), pos2(x(b), boxr.bottom())),
                0,
                Color32::from_rgba_unmultiplied(86, 215, 199, 36),
            );
        }
        line(
            &p,
            pos2(x(self.cursor), boxr.top()),
            pos2(x(self.cursor), boxr.bottom()),
            1.5,
            FG,
        )
    }
}
fn grid(p: &Painter, r: Rect, x: i32, y: i32) {
    fill(p, r, 3, rgb(0x12161b));
    for i in 0..x {
        let u = r.left() + r.width() * i as f32 / x as f32;
        line(p, pos2(u, r.top()), pos2(u, r.bottom()), 1., rgb(0x252c34))
    }
    for i in 1..y {
        let u = r.top() + r.height() * i as f32 / y as f32;
        line(p, pos2(r.left(), u), pos2(r.right(), u), 1., rgb(0x252c34))
    }
}
impl Studio {
    fn preview_panel(&mut self, ui: &mut Ui) {
        let mode = if self.monitor.live_input {
            "Live input   /   48 kHz"
        } else if self.live {
            "Buffered Preview   /   48 kHz"
        } else if self.offline {
            "Offline Render   /   WAV"
        } else {
            "Buffered Preview   /   48 kHz"
        };
        section(ui, mode);
        if !self.live && !self.offline && self.monitor.live_input && self.monitor.api != "reference"
        {
            ui.label(self.monitor.preset);
            ui.small(format!(
                "WASAPI {} · {} ARM frames",
                self.monitor.api, self.monitor.transfer
            ));
            ui.small(format!(
                "Target {:.1} ms before output",
                self.monitor.target as f32 / 48.
            ));
            if ui.button("Audio setup").clicked() {
                self.monitor.setup = true;
            }
        } else if !self.live && !self.offline {
            ui.horizontal(|ui| {
                ui.label("Buffer");
                ComboBox::from_id_salt("frames")
                    .selected_text(format!("{} frames", self.project.frames))
                    .show_ui(ui, |ui| {
                        for j in [32, 64, 128, 256, 512, 1024, 2048, 4096] {
                            ui.selectable_value(&mut self.project.frames, j, j.to_string());
                        }
                    });
            });
            if self.monitor.live_input || self.monitor.policy == "manual" {
                ui.add(Slider::new(&mut self.project.blocks, 1..=16).text("blocks"));
                ui.small(format!(
                    "{:.1} ms requested queue",
                    (self.project.frames * self.project.blocks) as f32 / 48.
                ));
            } else {
                ui.small(format!(
                    "{} policy · full-file loop {}",
                    self.monitor.policy,
                    if self.monitor.looping { "on" } else { "off" }
                ));
            }
            ui.small("Setup for devices and routing. Run uses software only for files.");
        }
        if self.live {
            let v = &self.status;
            let ready = v["primed"] == true;
            let lost = num(&v["preview_missed_frames"]) > 0.
                || num(&v["monitor"]["monitor_underruns"]) > 0.;
            let (message, tint) = if v["peripheral_only"] == true {
                ("Waiting for firmware audio", DIM)
            } else if v["preview_refilling"] == true {
                ("Gap · refilling queue", GOLD)
            } else if !ready {
                ("Filling queue", DIM)
            } else if lost {
                ("Running · gaps recorded", GOLD)
            } else {
                (
                    if self.monitor.live_input {
                        "Instrument · 48 kHz"
                    } else {
                        "Playing · 48 kHz"
                    },
                    TEAL,
                )
            };
            ui.colored_label(tint, message);
            let queued = num(&v["output_frames"]) / 48.;
            let lead = num(&v["preview_lead_ms"]);
            if self.monitor.live_input {
                if let Some(t) = v["monitor"]["monitor_pipeline_ms"].as_f64() {
                    row(ui, "Software queue", format!("{t:.1} ms"), FG);
                }
                if let Some(t) = v["monitor"]["monitor_period_frames"].as_u64() {
                    ui.small(format!("WASAPI {} · {t} frame period", self.monitor.api));
                }
            } else {
                row(ui, "Queued", format!("{queued:.1} / {lead:.1} ms"), FG);
            }
            if let Some(x) = v["speed"].as_f64() {
                row(ui, "Render pace", format!("{x:.2}×"), FG);
            }
            row(
                ui,
                "Output gaps",
                txt(&v["output_underruns"]),
                if lost { GOLD } else { FG },
            );
            ui.collapsing("Transport details", |ui| {
                for (label, key) in [
                    ("Late periods", "preview_late_callbacks"),
                    ("Missed frames", "preview_missed_frames"),
                    ("Recoveries", "preview_recoveries"),
                    ("Input frames", "input_frames"),
                    ("Input overruns", "input_overruns"),
                ] {
                    row(ui, label, txt(&v[key]), FG);
                }
                if let Some(x) = v["preview_peak_late_ms"].as_f64() {
                    row(ui, "Peak wake delay", format!("{x:.2} ms"), FG);
                }
                ui.small("Controls follow queued audio. Pace is virtual audio per host second.");
                if let Some(ms) = v["preview_control_ms"].as_f64() {
                    row(ui, "Control delay", format!("{ms:.1} ms"), FG);
                }
                ui.small("Physical round trip unmeasured.");
            });
        } else if let Some(s) = self.stats["speed"].as_f64() {
            row(ui, "Render throughput", format!("{s:.2}×"), TEAL);
            row(ui, "DAC frames", self.audio.out.pcm.len(), FG);
            row(
                ui,
                "SAI underruns",
                txt(&self.stats["health"]["underruns"]),
                FG,
            )
        } else {
            ui.colored_label(DIM, "Run for buffer telemetry or render offline.");
        }
    }
    pub fn sound(&mut self, ui: &mut Ui) {
        self.audio_strip(ui);
        let tall = ui.available_height() > 790.;
        let available = ui.available_height();
        let monitor_h = if self.audio.focus == 3 {
            0.
        } else if self.audio.hide {
            available * 0.41
        } else {
            available * 0.31
        };
        if monitor_h >= 117. {
            TopBottomPanel::bottom("analysis")
                .exact_height(monitor_h)
                .frame(Frame::new().inner_margin(Margin::symmetric(16, 6)))
                .show_inside(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(if self.live { "ARM signal" } else { "Analyze" })
                                .color(DIM),
                        );
                        for (s, source) in [("Input", true), ("Processed", false)] {
                            if pill(ui, s, self.audio.source == source).clicked() {
                                self.audio.source = source
                            }
                        }
                        if self.audio.out.pcm.is_empty() && !self.live {
                            self.audio.source = true;
                        }
                        ui.separator();
                        ui.label(
                            RichText::new("Peak hold · click meters to reset")
                                .color(FAINT)
                                .size(12.),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            for (i, t) in [(2, "Spectrum"), (1, "Scope"), (0, "Both")] {
                                if pill(ui, t, self.audio.focus == i).clicked() {
                                    self.audio.focus = i;
                                }
                            }
                        });
                    });
                    let r = ui.available_rect_before_wrap();
                    let meter = Rect::from_min_max(pos2(r.right() - 210., r.top()), r.max);
                    if ui.allocate_rect(meter, Sense::click()).clicked() {
                        self.audio.peaks = [0.; 4];
                    }
                    let p = ui.painter();
                    fill(p, meter, 6, BAR);
                    self.audio.meters(p, meter.shrink2(vec2(10., 8.)));
                    let w = r.width() - 222.;
                    for (i, title) in ["Oscilloscope", "Spectrum    /    Hann   ·   L + R mono"]
                        .iter()
                        .enumerate()
                    {
                        if self.audio.focus != 0 && self.audio.focus != i + 1 {
                            continue;
                        }
                        let width = if self.audio.focus == 0 {
                            w * 0.5 - 6.
                        } else {
                            w
                        };
                        let a = Rect::from_min_size(
                            r.min
                                + vec2(
                                    if self.audio.focus == 0 {
                                        i as f32 * (width + 12.)
                                    } else {
                                        0.
                                    },
                                    0.,
                                ),
                            vec2(width, r.height()),
                        );
                        fill(p, a, 6, BAR);
                        label(p, a.min + vec2(14., 17.), LEFT, title, 14., FG);
                        let graph =
                            Rect::from_min_max(a.min + vec2(14., 35.), a.max - vec2(16., 24.));
                        if graph.height() > 12. {
                            if i == 0 {
                                self.audio.trace(p, graph);
                            } else {
                                self.audio.fft(p, graph);
                            }
                        }
                    }
                });
        }
        if !self.audio.hide {
            let cap = (ui.available_height() - 220.).clamp(145., 295.);
            let compact = self.audio.compact;
            TopBottomPanel::bottom(if compact { "rack-small" } else { "rack-large" })
                .resizable(true)
                .height_range(132.0..=cap)
                .default_height(if compact {
                    146.
                } else if tall {
                    224.
                } else {
                    174.
                })
                .frame(
                    Frame::new()
                        .fill(BAR)
                        .inner_margin(Margin::symmetric(16, 6)),
                )
                .show_inside(ui, |ui| {
                    let height = ui
                        .available_height()
                        .min(if compact { 135. } else { cap - 10. });
                    let w = ui.available_width();
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(
                            vec2(164., height),
                            Layout::top_down(Align::Min),
                            |ui| {
                                section(ui, "Parameter rack");
                                ui.label(RichText::new("Hardware   /   ADC").size(13.).color(DIM));
                                ui.horizontal(|ui| {
                                    if pill(ui, if compact { "Expand" } else { "Compact" }, compact)
                                        .clicked()
                                    {
                                        self.audio.compact = !compact;
                                    }
                                    if icon(ui, 10, "Hide rack", false, 28.).clicked() {
                                        self.audio.hide = true;
                                    }
                                });
                                if height > 143. {
                                    ui.add_space(12.);
                                    ui.label(
                                        RichText::new(
                                            "Shift for fine control\nDouble-click for value",
                                        )
                                        .color(FAINT)
                                        .size(12.),
                                    );
                                }
                            },
                        );
                        ui.separator();
                        ui.allocate_ui(vec2(w - 504., height), |ui| {
                            ScrollArea::horizontal()
                                .auto_shrink([false, false])
                                .id_salt("controls")
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let mut count = 0;
                                        for i in 0..self.project.parts.len() {
                                            let c = &self.project.parts[i];
                                            if !analog(&c.kind) {
                                                continue;
                                            }
                                            let size = (height - 9.).max(96.);
                                            let width = (size * 1.02).clamp(136., 210.);
                                            let (r, _) = ui.allocate_exact_size(
                                                vec2(width, size),
                                                Sense::hover(),
                                            );
                                            let p = ui.painter_at(r);
                                            let ink = [TEAL, BLUE, VIOLET, GOLD][count % 4];
                                            count += 1;
                                            let center = r.center() - vec2(0., 2.);
                                            let radius = ((size - 51.) / 2.62).clamp(18., 57.);
                                            let h = ui.interact(
                                                Rect::from_center_size(
                                                    center,
                                                    Vec2::splat(radius * 2.55),
                                                ),
                                                ui.id().with(("pot", i)),
                                                Sense::click_and_drag(),
                                            );
                                            label(
                                                &p,
                                                r.center_top() + vec2(0., 10.),
                                                MID,
                                                fitted(
                                                    &p,
                                                    &c.label,
                                                    FontId::proportional(15.),
                                                    r.width() - 8.,
                                                ),
                                                15.,
                                                FG,
                                            );
                                            knob(
                                                &p,
                                                &self.tex,
                                                center,
                                                radius,
                                                c.v(),
                                                ink,
                                                h.hovered(),
                                                !c.wires[0].pin.is_empty(),
                                            );
                                            mono(
                                                &p,
                                                r.center_bottom() - vec2(0., 14.),
                                                MID,
                                                format!("{}  {}", c.wires[0].pin, c.readout()),
                                                13.,
                                                ink,
                                            );
                                            let reset = Rect::from_center_size(
                                                r.right_top() + vec2(-13., 13.),
                                                Vec2::splat(24.),
                                            );
                                            glyph(&p, reset.center(), 15, FAINT);
                                            if ui
                                                .interact(
                                                    reset,
                                                    ui.id().with(("reset", i)),
                                                    Sense::click(),
                                                )
                                                .on_hover_text("Reset to initial value")
                                                .clicked()
                                            {
                                                self.control(i, c.initial.clone(), false);
                                            }
                                            self.manipulate(ui, &h, i);
                                            h.on_hover_cursor(CursorIcon::ResizeVertical);
                                            line(
                                                &p,
                                                r.right_top() + vec2(-1., 8.),
                                                r.right_bottom() - vec2(1., 8.),
                                                1.,
                                                EDGE,
                                            );
                                        }
                                        if count == 0 {
                                            ui.colored_label(
                                                DIM,
                                                "No analog controls in this project.",
                                            );
                                        }
                                    });
                                });
                        });
                        ui.separator();
                        ui.allocate_ui_with_layout(
                            vec2(274., height),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ScrollArea::vertical()
                                    .id_salt("configuration")
                                    .show(ui, |ui| {
                                        self.preview_panel(ui);
                                    });
                            },
                        );
                    });
                });
        }
        Frame::new()
            .inner_margin(Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("Audio");
                    ui.separator();
                    ui.add_enabled_ui(!self.live && self.busy.is_empty(), |ui| {
                        if ui.button("Import").clicked() {
                            self.ask("audio")
                        }
                        if action(ui, "Render", true).clicked() {
                            self.execute("render")
                        }
                        if ui
                            .add_enabled(!self.audio.out.pcm.is_empty(), Button::new("Export"))
                            .clicked()
                        {
                            self.ask("export")
                        }
                    });
                    ui.separator();
                    if !self.monitor.live_input {
                        ui.add_enabled_ui(!self.live && self.busy.is_empty(), |ui| {
                            if tool(ui, 7, "", "Reset start marker", false, false).clicked() {
                                self.audio.cursor = 0.;
                                self.monitor.offset = 0;
                            }
                            if pill(ui, "Loop", self.monitor.looping)
                                .on_hover_text("Loop the whole file, preserving firmware state")
                                .clicked()
                            {
                                self.monitor.looping = !self.monitor.looping;
                            }
                        });
                    }
                    ui.monospace(format!("{:.3} s", self.audio.cursor / 48000.));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pill(ui, "Rack", !self.audio.hide).clicked() {
                            self.audio.hide = !self.audio.hide;
                        }
                        if pill(ui, "Analysis", self.audio.focus != 3).clicked() {
                            self.audio.focus = if self.audio.focus == 3 { 0 } else { 3 };
                        }
                        if ui.available_width() > 400.
                            && pill(ui, "+6 dB", self.audio.gain)
                                .on_hover_text("Waveform display gain only")
                                .clicked()
                        {
                            self.audio.gain = !self.audio.gain;
                        }
                        if pill(ui, "Overlay", self.audio.overlay).clicked() {
                            self.audio.overlay = !self.audio.overlay;
                        }
                        if ui.button("Fit").clicked() {
                            self.audio.zoom = 1.;
                            self.audio.pan = 0.;
                        }
                        if ui.button("+").clicked() {
                            self.audio.zoom *= 1.5
                        }
                        if ui.button("−").clicked() {
                            self.audio.zoom /= 1.5
                        }
                    });
                });
                ui.add_space(4.);
                let h = ui.available_height();
                let before = self.audio.cursor;
                let can_seek = !self.live && !self.monitor.live_input && self.busy.is_empty();
                self.audio.timeline(ui, h.max(76.), can_seek);
                if can_seek && before != self.audio.cursor {
                    self.monitor.offset = (self.audio.cursor as u64)
                        .min(self.audio.input.pcm.len().saturating_sub(1) as u64);
                }
            });
    }
}
