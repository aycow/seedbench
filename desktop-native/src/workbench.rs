use super::*;
use std::f32::consts::{FRAC_PI_2, TAU};
pub fn sector(delta: Vec2, n: usize) -> Option<usize> {
    if delta.length() < 34. {
        None
    } else {
        Some(
            (((delta.angle() + FRAC_PI_2) / TAU * n as f32).round() as i32).rem_euclid(n as i32)
                as usize,
        )
    }
}
fn cable(p: &Painter, path: &[Pos2], w: f32, c: Color32) {
    for (off, sz, col) in [
        (3., w + 3., Color32::from_black_alpha(120)),
        (0., w + 2., rgb(0x0a0d11)),
        (0., w, c),
        (-0.65, w * 0.3, Color32::from_white_alpha(65)),
    ] {
        p.add(Shape::line(
            path.iter().map(|o| *o + vec2(0., off)).collect(),
            Stroke::new(sz, col),
        ));
    }
}
fn route(a: Pos2, b: Pos2, z: f32, orth: bool) -> Vec<Pos2> {
    let d = (b.x - a.x).signum();
    let side = if b.y < a.y { -1. } else { 1. };
    if orth {
        let m = a.x + d * 48. * z;
        return vec![
            a,
            pos2(m, a.y),
            pos2(m, b.y - side * 36. * z),
            b - vec2(0., side * 36. * z),
            b,
        ];
    }
    let u = a + vec2(d * ((b.x - a.x).abs() * 0.48).max(60. * z), 0.);
    let v = b - vec2(0., side * 80. * z);
    (0..=40)
        .map(|i| {
            let t = i as f32 / 40.;
            let q = 1. - t;
            a + ((u - a) * 3. * q * q * t + (v - a) * 3. * q * t * t + (b - a) * t * t * t)
        })
        .collect()
}
pub fn width(p: &Part) -> f32 {
    if p.kind == "expression" {
        38.
    } else {
        50.
    }
}
impl Studio {
    fn place(&mut self, j: usize, xy: Pos2) {
        if self.project.parts.len() >= 64 || self.live {
            return;
        }
        self.begin();
        self.invalidate();
        let i = self.project.parts.len();
        let name = (1..)
            .map(|n| format!("{}{n}", TYPES[j]))
            .find(|id| !self.project.parts.iter().any(|p| &p.id == id))
            .unwrap();
        self.project
            .parts
            .push(Part::new(TYPES[j], &name, NAMES[j], xy.x, xy.y, &[], i));
        self.bench.selected = vec![i];
        self.bench.dismiss = false;
        self.bench.pinned = None;
        self.bench.edit = true;
    }
    fn act(&mut self, k: &str, at: Pos2) {
        let sel = self.bench.selected.clone();
        self.bench.dismiss = false;
        let k = match k {
            "Properties" => "Inspect",
            "Assign pin" => "Wire",
            "Duplicate" => "Copy",
            "Delete" if self.bench.wire.is_some() => "Detach",
            "Disconnect" => "Detach",
            "Capabilities" => "Details",
            "Inspect" if self.bench.pin.is_some() => "Details",
            _ => k,
        };
        let i = sel.first().copied();
        self.bench.menu = None;
        if self.live && !matches!(k, "Inspect" | "Value" | "Details" | "Fit" | "Library") {
            return;
        }
        match k {
            "Add pot" => self.place(0, at),
            "Grid" => {
                self.begin();
                self.project.grid = !self.project.grid;
            }
            "Paste" => {
                if let Some(mut p) = self.bench.clipboard.clone() {
                    if self.project.parts.len() < 64 {
                        self.place(TYPES.iter().position(|v| *v == p.kind).unwrap(), at);
                        let new = self.project.parts.last_mut().unwrap();
                        p.id = new.id.clone();
                        p.x = at.x;
                        p.y = at.y;
                        for w in &mut p.wires {
                            w.pin.clear();
                            w.points.clear();
                        }
                        *new = p;
                    }
                } else {
                    self.bench.library = true;
                }
            }
            "Monitor" => {
                self.bench.highlight = self.bench.pin;
                self.tab = 4;
                if let Some(pin) = self.bench.pin {
                    self.reg = if self.pins[pin].adc.is_empty() {
                        "gpio"
                    } else {
                        "adc"
                    }
                    .into();
                }
            }
            "Highlight" => self.bench.highlight = self.bench.pin,
            "Wire" if i.is_none() => self.mode(2),
            "Inspect" if i.is_none() => self.mode(0),
            "Detach" if self.bench.pin.is_some() => {
                if let Some(path) = self
                    .bench
                    .routes
                    .wires
                    .iter()
                    .find(|q| Some(q.pad) == self.bench.pin)
                {
                    let (n, j) = path.source;
                    self.begin();
                    self.project.parts[n].wires[j].pin.clear();
                    self.invalidate()
                }
            }
            "Reset" => {
                if let Some(i) = i {
                    self.begin();
                    self.control(i, self.project.parts[i].initial.clone(), false);
                }
            }
            "Library" => self.bench.library = true,
            "Fit" => self.fit(),
            "Undo" => self.history(false),
            "Redo" => self.history(true),
            "Record" => self.record = !self.record,
            "Pot" | "Button" | "LED" => self.place(
                match k {
                    "Pot" => 0,
                    "Button" => 3,
                    _ => 7,
                },
                at,
            ),
            "Connect" if self.bench.pending.is_none() => {
                self.bench.anchor = self.bench.pin;
                self.bench.edit = true;
                self.bench.wire_mode = true;
            }
            "Connect" => {
                if let (Some(pin), Some((i, j))) = (self.bench.pin, self.bench.pending) {
                    self.begin();
                    if self.project.connect(i, j, &self.pins[pin]) {
                        self.bench.pending = None;
                        self.invalidate()
                    }
                }
            }
            "Details" => {
                if let Some(pin) = self.bench.pin.and_then(|i| self.pins.get(i)) {
                    if self.messages.len() >= 160 {
                        self.messages.pop_front();
                    }
                    self.messages.push_back(pin.title());
                    self.drawer = 1;
                } else {
                    self.drawer = 2;
                }
            }
            _ => {
                if let Some(i) = i {
                    let j = self.bench.wire.filter(|w| w.0 == i).map_or(0, |w| w.1);
                    match k {
                        "Value" => self.bench.entry = Some(i),
                        "Inspect" | "Rename" => {
                            self.bench.edit = !self.live;
                            self.bench.rename = k == "Rename";
                            self.bench.pinned = None;
                        }
                        "Wire" => {
                            self.bench.edit = true;
                            self.bench.pending = Some((i, j))
                        }
                        _ => {
                            self.begin();
                            self.invalidate();
                            match k {
                                "Color" => {
                                    let w = &mut self.project.parts[i].wires[j];
                                    let n = CABLES.iter().position(|c| *c == w.color).unwrap_or(0);
                                    w.color = CABLES[(n + 1) % CABLES.len()].into();
                                }
                                "Waypoint" => {
                                    let w = &mut self.project.parts[i].wires[j];
                                    if w.points.len() < 128 {
                                        w.points
                                            .push([("x".into(), at.x), ("y".into(), at.y)].into());
                                        self.bench.edit = true;
                                    }
                                }
                                "Reroute" => {
                                    let w = &mut self.project.parts[i].wires[j];
                                    w.points.clear();
                                    w.orthogonal = false;
                                }
                                "Delete" => {
                                    self.bench.pinned = None;
                                    self.bench.moving_point = None;
                                    let mut n = 0;
                                    self.project.parts.retain(|_| {
                                        n += 1;
                                        !sel.contains(&(n - 1))
                                    });
                                    self.bench.selected.clear();
                                    self.bench.entry = None;
                                    self.bench.held = None;
                                    self.bench.wire = None;
                                    self.bench.pending = None;
                                }
                                "Rotate" => {
                                    for i in sel {
                                        let part = &mut self.project.parts[i];
                                        part.rotation = (part.rotation + 90.) % 360.;
                                    }
                                }
                                "Detach" => self.project.parts[i].wires[j].pin.clear(),
                                "Route" => {
                                    let w = &mut self.project.parts[i].wires[j];
                                    w.orthogonal = !w.orthogonal;
                                }
                                "Copy" => {
                                    self.bench.clipboard = Some(self.project.parts[i].clone());
                                    self.bench.selected.clear();
                                    for ix in sel {
                                        if self.project.parts.len() >= 64 {
                                            break;
                                        }
                                        let mut copy = self.project.parts[ix].clone();
                                        copy.x += 96.;
                                        copy.y += 72.;
                                        copy.id = (1..)
                                            .map(|n| format!("copy{n}"))
                                            .find(|id| {
                                                !self.project.parts.iter().any(|p| &p.id == id)
                                            })
                                            .unwrap();
                                        for w in &mut copy.wires {
                                            w.pin.clear()
                                        }
                                        self.bench.selected.push(self.project.parts.len());
                                        self.project.parts.push(copy);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
    }
    pub fn fit(&mut self) {
        self.bench.pan = Vec2::ZERO;
        self.bench.zoom = 1.;
    }
    fn library(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.heading("Components");
            if tool(ui, 10, "", "Collapse", false, false).clicked() {
                self.bench.library = false;
            }
        });
        ui.add_space(6.);
        ui.add(
            TextEdit::singleline(&mut self.bench.filter)
                .hint_text("Search components")
                .desired_width(175.),
        );
        let search = self.bench.filter.to_lowercase();
        ScrollArea::vertical().show(ui, |ui| {
            for (cat, range) in [("Analog", 0..3), ("Digital", 3..7), ("Indicators", 7..10)] {
                section(ui, cat);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(4.);
                    for j in range {
                        if !NAMES[j].to_lowercase().contains(&search) {
                            continue;
                        }
                        let (r, h) =
                            ui.allocate_exact_size(vec2(85., 81.), Sense::click_and_drag());
                        if h.hovered() {
                            fill(ui.painter(), r, 6, SOFT)
                        }
                        device(
                            ui.painter(),
                            &self.tex,
                            TYPES[j],
                            r.center() - vec2(0., 10.),
                            0.51,
                            0.65,
                            h.hovered(),
                            0.,
                        );
                        label(
                            ui.painter(),
                            r.center_bottom() - vec2(0., 11.),
                            MID,
                            NAMES[j],
                            12.,
                            FG,
                        );
                        if !self.live && h.drag_started() {
                            self.bench.drag = Some(j)
                        }
                        if h.clicked() {
                            self.place(j, pos2(-305., -205.))
                        }
                        h.on_hover_text("Drag to place or click to insert");
                    }
                });
            }
        });
    }
    fn inspector(&mut self, ui: &mut Ui, i: usize) {
        let k = self.project.parts[i].kind.clone();
        ui.horizontal(|ui| {
            ui.heading("Inspector");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon(ui, 10, "Dismiss", false, 28.).clicked() {
                    self.bench.dismiss = true;
                    self.bench.pinned = None;
                }
                if icon(ui, 27, "Pin inspector", self.bench.pinned.is_some(), 28.).clicked() {
                    self.bench.pinned = if self.bench.pinned.is_none() {
                        Some(i)
                    } else {
                        None
                    };
                }
            });
        });
        section(ui, NAMES[TYPES.iter().position(|a| *a == k).unwrap()]);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 118.), Sense::hover());
        let p = &self.project.parts[i];

        let v = if output(&k) {
            signal(&self.status_data()["controls"][&p.id])
        } else {
            p.v()
        };
        part_art(
            ui.painter(),
            &self.tex,
            &k,
            r.center(),
            1.1,
            v,
            false,
            p.rotation,
            finish(p),
            self.bench.held == Some((i, true)),
            p.side(),
        );
        row(ui, "Control ID", &p.id, DIM);
        row(
            ui,
            "Value",
            if output(&k) {
                output_label(&self.status_data()["controls"][&p.id])
            } else {
                p.readout()
            },
            TEAL,
        );
        ui.add_enabled_ui(!self.live, |ui| {
            let rename = ui.add(
                TextEdit::singleline(&mut self.project.parts[i].label)
                    .char_limit(48)
                    .hint_text("Label"),
            );
            if self.bench.rename {
                rename.request_focus();
                self.bench.rename = false;
            }
            let options: &[&str] = match k.as_str() {
                "button" => &["Red", "Blue", "Footswitch"],
                "expression" => &["Tread", "Slider"],
                k if output(k) => &["Green", "Amber", "Blue"],
                _ => &[],
            };
            if let Some(default) = options.first() {
                let old = finish(&self.project.parts[i]).to_string();
                let mut choice = if options.contains(&old.as_str()) {
                    old.as_str()
                } else {
                    *default
                };
                let prior = choice;
                ComboBox::from_id_salt("finish")
                    .selected_text(choice)
                    .show_ui(ui, |ui| {
                        for item in options {
                            ui.selectable_value(&mut choice, *item, *item);
                        }
                    });
                if choice != prior {
                    self.begin();
                    self.project.parts[i]
                        .more
                        .insert("appearance".into(), json!(choice));
                }
            }
            section(ui, "Signal mapping");
            for j in 0..self.project.parts[i].wires.len() {
                let w = &self.project.parts[i].wires[j];
                let pin = w.pin.clone();
                let mut dest = pin.clone();
                let mut c = w.color.clone();
                let mut orth = w.orthogonal;
                ui.horizontal(|ui| {
                    ui.label(if k == "encoder" {
                        ["A", "B", "Push"][j]
                    } else {
                        "Signal"
                    });
                    ComboBox::from_id_salt(("pin", j))
                        .selected_text(if pin.is_empty() { "Unwired" } else { &pin })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut dest, String::new(), "Unwired");
                            for pin in &self.pins {
                                if self.project.accepts(i, j, pin) {
                                    ui.selectable_value(
                                        &mut dest,
                                        if analog(&k) {
                                            pin.adc.clone()
                                        } else {
                                            pin.id.clone()
                                        },
                                        pin.title(),
                                    );
                                }
                            }
                        });
                    if tool(ui, 9, "", "Pick on board", false, false).clicked() {
                        self.bench.edit = true;
                        self.bench.pending = Some((i, j))
                    }
                });
                ui.horizontal(|ui| {
                    for color in CABLES {
                        let (r, h) = ui.allocate_exact_size(Vec2::splat(18.), Sense::click());
                        dot(
                            ui.painter(),
                            r.center(),
                            6.5,
                            Color32::from_hex(color).unwrap(),
                        );
                        if c == color {
                            ui.painter().circle_stroke(r.center(), 8.5, (1., FG));
                        }
                        if h.clicked() {
                            c = color.into()
                        }
                    }
                });
                ui.checkbox(&mut orth, "Orthogonal routing");
                if (dest.as_str(), c.as_str(), orth)
                    != (pin.as_str(), w.color.as_str(), w.orthogonal)
                {
                    self.begin();
                    self.invalidate();
                    let w = &mut self.project.parts[i].wires[j];
                    w.color = c;
                    w.pin = dest;
                    w.orthogonal = orth;
                }
            }
            ui.collapsing("Advanced", |ui| {
                if k == "encoder" {
                    let mut edge = self.project.parts[i]
                        .more
                        .get("edge")
                        .and_then(Value::as_u64)
                        .unwrap_or(3);
                    if ui
                        .add(Slider::new(&mut edge, 1..=100).suffix(" ms / edge"))
                        .changed()
                    {
                        self.project.parts[i]
                            .more
                            .insert("edge".into(), json!(edge));
                        self.invalidate()
                    }
                } else if !analog(&k) && !output(&k) {
                    let mut low = self.project.parts[i]
                        .more
                        .get("low")
                        .and_then(Value::as_bool)
                        .unwrap_or(k != "input");
                    if ui.checkbox(&mut low, "Active low").changed() {
                        self.project.parts[i].more.insert("low".into(), json!(low));
                        self.invalidate()
                    }
                }
                let part = &self.project.parts[i];
                row(ui, "Position", format!("{:.0} / {:.0}", part.x, part.y), FG);
            });
            ui.horizontal(|ui| {
                for a in ["Rotate", "Copy", "Delete"] {
                    if ui.button(a).clicked() {
                        if self.bench.pinned.is_some() {
                            self.bench.selected = vec![i];
                        }
                        self.bench.wire = None;
                        self.bench.pin = None;
                        self.act(a, Pos2::ZERO);
                        break;
                    }
                }
            });
        });
    }
    pub fn manipulate(&mut self, ui: &Ui, h: &Response, i: usize) {
        let part = &self.project.parts[i];
        let k = part.kind.clone();
        if output(&k) || !self.busy.is_empty() {
            return;
        }
        let (delta, shift, wheel, arrow, reset, down) = ui.input(|s| {
            (
                s.pointer.delta(),
                s.modifiers.shift,
                s.raw_scroll_delta.y,
                (s.key_pressed(Key::ArrowUp) as i32 - s.key_pressed(Key::ArrowDown) as i32) as f32,
                s.key_pressed(Key::Home),
                s.pointer.primary_down(),
            )
        });
        if h.clicked() || h.drag_started() {
            h.request_focus()
        }
        let delta = if ui.input(|s| s.modifiers.alt) && h.dragged() {
            let a = h
                .hover_pos()
                .or_else(|| h.interact_pointer_pos())
                .unwrap_or(h.rect.center())
                - h.rect.center();
            vec2(0., -turn(a - delta, a) * 34.)
        } else {
            delta
        };
        if h.dragged() && (analog(&k) || k == "encoder") {
            let p = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, h.id));
            let q = h.rect.center_top() - vec2(0., 14.);
            fill(&p, Rect::from_center_size(q, vec2(106., 26.)), 5, BG);
            mono(&p, q, MID, part.readout(), 13., TEAL);
        }
        let step = if h.hovered() {
            wheel.signum() * if wheel.abs() > 0. { 1. } else { 0. }
        } else {
            0.
        } + if h.has_focus() { arrow } else { 0. };
        if analog(&k) {
            if h.double_clicked() {
                self.bench.entry = Some(i)
            }
            let y = if h.dragged_by(PointerButton::Primary) {
                -delta.y
            } else {
                0.
            };
            let v = if h.has_focus() && reset {
                num(&part.initial)
            } else {
                part.v() + (y / 160. + step * 0.01) * if shift { 0.1 } else { 1. }
            }
            .clamp(0., 1.);
            if v != part.v() {
                self.control(i, json!(v), false)
            }
        } else if k == "encoder" {
            let x = if h.dragged_by(PointerButton::Primary) {
                ui.ctx().data_mut(|m| {
                    let t = m.get_temp_mut_or(h.id.with("turn"), 0f32);
                    *t -= delta.y;
                    let n = (*t / 9.).trunc();
                    *t -= n * 9.;
                    n
                })
            } else {
                step
            };
            if x != 0. {
                self.control(i, json!((x as i32).clamp(-128, 128)), false)
            }
            if h.clicked() {
                self.control(i, json!(true), true);
                self.bench.held = Some((i, true));
                self.bench.release = Some(Instant::now() + Duration::from_millis(78));
                ui.ctx().request_repaint_after(Duration::from_millis(80));
            }
        } else if k == "button" {
            if h.is_pointer_button_down_on() && down && self.bench.held.is_none() {
                self.control(i, json!(true), false);
                self.bench.held = Some((i, false));
            }
        } else if h.clicked() {
            self.control(i, json!(part.value != true), false)
        }
    }
    pub fn workbench(&mut self, ui: &mut Ui) {
        if self.bench.library {
            SidePanel::left("library")
                .exact_width(208.)
                .resizable(false)
                .frame(panel())
                .show_inside(ui, |ui| self.library(ui));
        }
        if let Some(i) = self
            .bench
            .pinned
            .or(self.bench.selected.first().copied())
            .filter(|&i| {
                i < self.project.parts.len()
                    && !self.bench.dismiss
                    && (self.bench.menu.is_none() || self.bench.pinned.is_some())
                    && (!self.bench.moving || self.bench.was_inspected)
            })
        {
            SidePanel::right("inspect")
                .min_width(254.)
                .default_width(276.)
                .max_width(420.)
                .resizable(true)
                .frame(panel())
                .show_inside(ui, |ui| {
                    ScrollArea::vertical().show(ui, |ui| self.inspector(ui, i));
                });
        }
        let r = ui.available_rect_before_wrap();
        fill(ui.painter(), r, 0, CANVAS);
        self.canvas(ui, r);
        let wide = r.width() > 730.;
        for (id, pos, w) in [
            (0, r.left_top() + vec2(16., 14.), 326.),
            (
                1,
                if wide {
                    r.right_top() + vec2(-368., 14.)
                } else {
                    r.right_bottom() - vec2(368., 54.)
                },
                352.,
            ),
        ] {
            let rect = Rect::from_min_size(pos, vec2(w, 42.));
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(rect.shrink2(vec2(6., 4.)))
                    .id_salt(id),
                |ui| {
                    fill(
                        ui.painter(),
                        rect.translate(vec2(0., 3.)),
                        7,
                        Color32::from_black_alpha(52),
                    );
                    fill(ui.painter(), rect, 7, BAR);
                    border(ui.painter(), rect, 7, EDGE);
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.;
                        if id == 0 {
                            let mode = if self.bench.pan_mode {
                                4
                            } else if self.bench.wire_mode || self.bench.pending.is_some() {
                                2
                            } else if self.bench.edit {
                                0
                            } else {
                                1
                            };
                            for (j, (g, t)) in [
                                (17, "Select · S"),
                                (18, "Interact · I"),
                                (19, "Wire · W"),
                                (9, "Add component · A"),
                                (20, "Pan · Space"),
                                (21, "Undo · Ctrl Z"),
                                (22, "Redo · Ctrl Y"),
                            ]
                            .iter()
                            .enumerate()
                            {
                                if j == 5 {
                                    ui.separator();
                                }
                                let enabled = !self.live || matches!(j, 1 | 3 | 4);
                                if ui
                                    .add_enabled_ui(enabled, |ui| {
                                        icon(
                                            ui,
                                            *g,
                                            t,
                                            mode == j || j == 3 && self.bench.library,
                                            32.,
                                        )
                                    })
                                    .inner
                                    .clicked()
                                {
                                    match j {
                                        3 => self.bench.library = !self.bench.library,
                                        5 | 6 => self.history(j == 6),
                                        _ => self.mode(j),
                                    }
                                }
                            }
                            ui.add_space(4.);
                            ui.label(
                                RichText::new(["Select", "Interact", "Wire", "", "Pan"][mode])
                                    .color(TEAL)
                                    .size(13.),
                            );
                        } else {
                            ui.add_enabled_ui(!self.live, |ui| {
                                let mut seed = self.project.board == "seed3";
                                ComboBox::from_id_salt("board")
                                    .width(118.)
                                    .selected_text(if seed { "Daisy Seed3" } else { "Seed2 DFM" })
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut seed, true, "Daisy Seed3");
                                        ui.selectable_value(&mut seed, false, "Seed2 DFM");
                                    });
                                if seed != (self.project.board == "seed3") {
                                    self.select_board(seed);
                                }
                                if icon(ui, 30, "Arrange circuit", false, 30.).clicked() {
                                    self.begin();
                                    routes::arrange(&mut self.project, &self.pins);
                                    self.fit();
                                }
                            });
                            if icon(ui, 24, "Snap to grid", self.project.grid, 30.).clicked() {
                                self.project.grid = !self.project.grid;
                            }
                            ui.separator();
                            if icon(ui, 26, "Zoom out", false, 26.).clicked() {
                                self.scale(0.8);
                            }
                            ui.label(
                                RichText::new(format!(
                                    "{:>3}%",
                                    (100. * self.bench.zoom).round() as i32
                                ))
                                .monospace()
                                .color(DIM),
                            );
                            if icon(ui, 9, "Zoom in", false, 26.).clicked() {
                                self.scale(1.25);
                            }
                            if icon(ui, 23, "Fit · F", false, 30.).clicked() {
                                self.fit();
                            }
                        }
                    });
                },
            );
        }
    }
    fn scale(&mut self, d: f32) {
        let z = self.bench.zoom;
        self.bench.zoom = (z * d).clamp(0.23, 5.);
        self.bench.pan *= self.bench.zoom / z;
    }
    fn mode(&mut self, j: usize) {
        self.bench.edit = j == 0 || j == 2;
        self.bench.pan_mode = j == 4;
        self.bench.pin = None;
        self.bench.wire_mode = j == 2;
        self.bench.pending = None;
        self.bench.anchor = None;
        self.bench.wire = None;
        if j == 1 {
            self.bench.selected.clear()
        }
    }
    fn canvas(&mut self, ui: &mut Ui, r: Rect) {
        let ctx = ui.ctx().clone();
        let p = ui.painter_at(r);
        let mut m = if self.qa.mode == "--gallery" {
            if self.bench.pending.is_some() {
                r.center() + vec2(40., 153.)
            } else {
                r.center() + vec2(0., r.height() * 0.42)
            }
        } else {
            ctx.pointer_hover_pos().unwrap_or(r.center())
        };
        let space = ctx.input(|s| s.key_down(Key::Space)) && !ctx.wants_keyboard_input();
        let explicit_pan = space || self.bench.pan_mode;
        let pointer = ctx.pointer_interact_pos();
        let (pressed, held, moved) = ctx.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.is_decidedly_dragging(),
            )
        });
        if pressed || !held || pointer.is_none() || !self.dialog.is_empty() || self.monitor.setup {
            self.bench.canvas_press = None;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape) || !i.focused) {
            self.bench.canvas_press = None;
        }
        // Capture the gesture at press time. Crossing a component must not turn it.
        let dragging_canvas = self.bench.canvas_press.is_some() && moved;
        let pan = explicit_pan || dragging_canvas;
        if (m.y < r.top() + 60.
            && (m.x < r.left() + 344. || r.width() > 730. && m.x > r.right() - 372.)
            || r.width() <= 730. && m.y > r.bottom() - 56.)
            && self.bench.menu.is_none()
        {
            m = pos2(-9999., -9999.)
        }
        let (down, up, right, release, delta, scroll, shift, esc) = ctx.input(|s| {
            (
                s.pointer.middle_down() || pan && s.pointer.primary_down(),
                s.pointer.primary_released(),
                s.pointer.button_pressed(PointerButton::Secondary),
                s.pointer.button_released(PointerButton::Secondary),
                s.pointer.delta(),
                s.smooth_scroll_delta.y,
                s.modifiers.shift,
                s.key_pressed(Key::Escape),
            )
        });
        if esc {
            self.bench.anchor = None;
            self.bench.highlight = None;
            self.bench.moving_point = None;
            self.bench.selected.clear();
            self.bench.pending = None;
            self.bench.menu = None;
            self.bench.pin = None;
            self.bench.wire_mode = false;
            self.bench.entry = None;
            self.bench.wire = None;
        }
        if !ctx.wants_keyboard_input() && self.dialog.is_empty() && self.bench.menu.is_none() {
            if !self.live && !ctx.input(|s| s.modifiers.command) {
                for (k, mode) in [(Key::S, 0), (Key::I, 1), (Key::W, 2), (Key::A, 3)] {
                    if ctx.input(|s| s.key_pressed(k)) {
                        if mode == 3 {
                            self.bench.library = !self.bench.library
                        } else {
                            self.mode(mode)
                        }
                    }
                }
            }
            for (key, act) in [
                (Key::F, "Fit"),
                (Key::Delete, "Delete"),
                (Key::F2, "Rename"),
            ] {
                if ctx.input(|s| s.key_pressed(key)) {
                    self.act(act, r.center())
                }
            }
            if ctx.input_mut(|s| s.consume_key(Modifiers::COMMAND, Key::Z)) {
                self.history(false)
            }
            if ctx.input_mut(|s| s.consume_key(Modifiers::COMMAND, Key::Y)) {
                self.history(true)
            }
            if ctx.input_mut(|s| s.consume_key(Modifiers::COMMAND, Key::C)) {
                if let Some(&i) = self.bench.selected.first() {
                    self.bench.clipboard = Some(self.project.parts[i].clone());
                }
            }
            if ctx.input_mut(|s| s.consume_key(Modifiers::COMMAND, Key::D)) {
                self.act("Copy", r.center())
            }
        }
        if let (Some((start, origin)), Some(pos)) = (self.bench.canvas_press, pointer) {
            if dragging_canvas {
                self.bench.pan = origin + (pos - start);
                ctx.set_cursor_icon(CursorIcon::Grabbing);
            }
        } else if down && r.contains(m) && self.dialog.is_empty() && self.bench.menu.is_none() {
            self.bench.pan += delta;
        }
        let mut extent = vec2(980., 568.);
        for c in &self.project.parts {
            extent = extent.max(c.position().to_vec2().abs() * 2. + vec2(180., 216.))
        }
        let fit = (r.width() / extent.x).min(r.height() / extent.y);
        let z = fit * self.bench.zoom;
        let cam = Camera {
            center: r.center() + self.bench.pan - vec2(0., 5. * fit),
            zoom: z,
        };
        let pt = cam.inverse(m);
        if r.contains(m)
            && !ctx.wants_keyboard_input()
            && self.dialog.is_empty()
            && ctx.input_mut(|s| s.consume_key(Modifiers::COMMAND, Key::V))
        {
            self.act("Paste", pt);
        }

        let part = self
            .project
            .parts
            .iter()
            .rposition(|c| (pt - c.position()).abs().x < width(c) && (pt.y - c.y).abs() < 51.);
        let open = self.bench.menu.is_some();
        if r.contains(m)
            && !open
            && self.dialog.is_empty()
            && !held
            && scroll != 0.
            && (part.is_none() || self.bench.edit)
        {
            let a = self.bench.zoom;
            self.bench.zoom = (a * (scroll * 0.003).exp()).clamp(0.23, 5.);
            self.bench.pan += (m - cam.center) * (1. - self.bench.zoom / a);
            ctx.request_repaint();
        }
        let mut grid = 24. * z;
        while grid < 17. {
            grid *= 2.
        }
        while grid > 40. {
            grid *= 0.5
        }
        let uv = |a: Pos2| ((a - cam.center) / grid + Vec2::splat(0.5)).to_pos2();
        p.image(
            self.tex.grid(),
            r,
            Rect::from_min_max(uv(r.min), uv(r.max)),
            Color32::WHITE,
        );
        let seed = self.project.board == "seed3";
        let led_id = self
            .project
            .parts
            .iter()
            .find(|p| output(&p.kind) && p.wires.first().is_some_and(|w| w.pin == "LED"))
            .map_or("BoardLED", |p| p.id.as_str());
        let light = signal(&self.status_data()["controls"][led_id]) > 0.;
        board::pcb(&p, cam, seed, light, &self.tex);
        let mut hovered = None;
        for (j, pin) in self.pins.iter().enumerate() {
            let o = cam.at(pin.xy);
            let a = if seed { 5.1 } else { 4.0 };
            let hot = o.distance(m)
                < if self.bench.pending.is_some() {
                    (a * z * 1.5).max(13.)
                } else {
                    (a * z + 2.).max(5.)
                }
                && !open
                && hovered
                    .is_none_or(|n: usize| cam.at(self.pins[n].xy).distance(m) > o.distance(m));
            if hot {
                hovered = Some(j)
            }
            let ok = self
                .bench
                .pending
                .is_some_and(|(i, j)| self.project.accepts(i, j, pin));
            let c = if hot {
                FG
            } else if ok {
                TEAL
            } else {
                rgb(0xe6bb80)
            };
            if self.tex.legacy() && z > 0.4 {
                dot(&p, o, (a + 1.4) * z, rgb(0x151618));
                dot(&p, o, a * z, c);
                p.circle_stroke(o, a * z, (0.65 * z, rgb(0xa97935)));
                dot(&p, o - vec2(1.2, 3.8) * z, 0.83 * z, FG);
                dot(
                    &p,
                    o,
                    a * z * 0.57,
                    if pin.id == "LED" && light { TEAL } else { BG },
                );
            }
            if hot || ok || self.bench.highlight == Some(j) {
                p.circle_stroke(o, (a + 3.) * z, (1.5, c));
            }
        }
        let mut terminal = None;
        let mut over_wire = None;
        self.bench.routes.update(&self.project, &self.pins);
        for path in &mut self.bench.routes.wires {
            let hot = !open && path.hit(pt, z);
            if hot {
                over_wire = Some(path.source)
            }
            let on = hot
                || self.bench.wire == Some(path.source)
                || self.bench.highlight == Some(path.pad);
            path.paint(&p, cam, on);
            let b = cam.at(self.pins[path.pad].xy);
            let ink = path.color;
            dot(&p, b, 5.1 * z, BG);
            dot(&p, b, 4. * z, ink);
            dot(&p, b, 1.9 * z, BG);
            if on {
                p.circle_stroke(b, 7. * z, (1.4, ink));
            }
        }
        if z > 1.5 && (self.bench.zoom > 1.15 || self.project.view == "Physical") {
            for (j, pin) in self.pins.iter().enumerate() {
                let o = cam.at(pin.xy);
                if !seed && z > 2.0 && pin.id != "LED" {
                    mono(&p, o + vec2(0., 5.3 * z), MID, &pin.pad, 3.2 * z, FG);
                }
                if z > 1.5 && seed && pin.id != "LED" {
                    mono(
                        &p,
                        o - vec2(0., pin.xy.y.signum() * 10. * z),
                        MID,
                        &pin.pad,
                        5.4 * z,
                        DIM,
                    );
                    let offset = if self.bench.routes.wires.iter().any(|w| w.pad == j) {
                        if pin.xy.y < 0. {
                            -8. * z
                        } else {
                            8. * z
                        }
                    } else {
                        0.
                    };
                    if !pin.adc.is_empty() {
                        mono(
                            &p,
                            o + vec2(offset, pin.xy.y.signum() * 30. * z),
                            MID,
                            &pin.adc,
                            5. * z,
                            BLUE,
                        );
                    }
                    if pin.id != "LED" {
                        mono(
                            &p,
                            o + vec2(offset, pin.xy.y.signum() * 22. * z),
                            MID,
                            if pin.id.is_empty() {
                                &pin.desc
                            } else {
                                &pin.id
                            },
                            5.8 * z,
                            FG,
                        );
                    }
                }
            }
        }
        for (i, c) in self.project.parts.iter().enumerate() {
            for (j, w) in c.wires.iter().enumerate() {
                let a = cam.at(c.terminal(j));
                let d = c.outward();
                let ink = Color32::from_hex(&w.color).unwrap_or(TEAL);
                let hot = m.distance(a) < (9. * z).max(6.);
                if hot {
                    terminal = Some((i, j));
                }
                if self.tex.legacy() {
                    let root = a - d * 26. * z;
                    line(&p, root, a, 16. * z, rgb(0x080b0e));
                    line(&p, root, a, 14. * z, rgb(0x515760));
                    line(&p, root, a, 11.8 * z, rgb(0x2b3036));
                } else {
                    self.tex.draw(&p, "lug", a, z, d.angle(), Color32::WHITE);
                }
                if !w.pin.is_empty() {
                    // Stop the insulation at the ferrule. The route and hit point
                    // still start on the exact center of the plated eyelet.
                    let at = |x: f32| a + d * x * z;
                    line(&p, a, at(12.), 6.2 * z, BG);
                    line(&p, a, at(12.), 3.8 * z, ink);
                    if !self.tex.legacy() && z > 0.75 {
                        line(&p, at(5.6), at(10.3), 5.6 * z, rgb(0x23262c));
                        line(&p, at(5.6), at(10.3), 3.5 * z, ink.gamma_multiply(0.64));
                        let t = d.rot90() * z;
                        line(
                            &p,
                            at(6.) - t * 2.55,
                            at(6.) + t * 2.55,
                            1.28 * z,
                            rgb(0xbbb6a9),
                        );
                    }
                }
                if self.tex.legacy() {
                    dot(&p, a, 7. * z, rgb(0x111419));
                    p.circle_stroke(a, 5.4 * z, (1.45 * z, if hot { FG } else { ink }));
                }
                dot(&p, a, 2.7 * z, if w.pin.is_empty() { BG } else { ink });
                if hot {
                    p.circle_stroke(a, 8. * z, (1., TEAL));
                }
                if z > 0.74 {
                    let name = if self.project.view == "Physical" {
                        if c.kind == "encoder" {
                            ["A", "B", "SW"][j]
                        } else {
                            "SIG"
                        }
                    } else {
                        &w.pin
                    };
                    mono(
                        &p,
                        a + terminal_label_offset(d) * z,
                        MID,
                        name,
                        (9. * z).min(17.),
                        ink,
                    );
                }
            }
        }
        if let Some((i, j)) = self.bench.pending {
            let a = cam.at(self.project.parts[i].terminal(j));
            let target = hovered.map(|n| cam.at(self.pins[n].xy)).unwrap_or(m);
            let c = if hovered.is_some_and(|n| !self.project.accepts(i, j, &self.pins[n])) {
                RED
            } else {
                TEAL
            };
            cable(&p, &route(a, target, z, false), 2.6, c);
            dot(&p, target, 4., c);
            if c == RED {
                label(
                    &p,
                    target + vec2(10., 23.),
                    LEFT,
                    "Incompatible or occupied",
                    13.,
                    RED,
                );
            }
        }
        if let Some(n) = self.bench.anchor {
            line(&p, cam.at(self.pins[n].xy), m, 2., TEAL);
        }
        if let Some((i, j)) = self.bench.wire {
            let wire = &self.project.parts[i].wires[j];
            for (idx, a) in wire.points.iter().filter_map(routes::waypoint).enumerate() {
                let q = cam.at(a);
                dot(&p, q, 6., TEAL);
                dot(&p, q, 3.5, BG);
                if !self.live && !pan && q.distance(m) < 9. && pressed {
                    self.bench.moving_point = Some(idx);
                }
            }
            if let Some(k) = self.bench.moving_point {
                if ctx.input(|s| s.pointer.primary_pressed()) {
                    self.begin();
                }
                if let Some(a) = self.project.parts[i].wires[j].points.get_mut(k) {
                    a.insert("x".into(), pt.x);
                    a.insert("y".into(), pt.y);
                }
                if up {
                    self.bench.moving_point = None;
                }
            }
        }
        for i in 0..self.project.parts.len() {
            let c = &self.project.parts[i];
            let o = cam.at(c.position());
            let rec = Rect::from_center_size(o, vec2(107., 107.) * z);
            if !r.intersects(rec.expand(40. * z)) {
                continue;
            }
            let hot = part == Some(i) && !open;
            let sel = self.bench.selected.contains(&i);
            let state = &self.status_data()["controls"][&c.id];
            let out = output(&c.kind);
            let val = if out { signal(state) } else { c.v() };
            let fade = ctx.animate_bool_with_time(
                Id::new(("sel", i)),
                sel || hot,
                if self.prefs.reduced {
                    0.
                } else if sel {
                    0.10
                } else {
                    0.08
                },
            );
            if fade > 0. {
                border(
                    &p,
                    rec.expand(8.),
                    7,
                    (if sel { TEAL } else { STRONG }).gamma_multiply(fade),
                )
            }
            if self.bench.moving && sel {
                for other in &self.project.parts {
                    if c.id == other.id {
                        continue;
                    }
                    let b = cam.at(other.position());
                    if (o.x - b.x).abs() < 6. || (o.y - b.y).abs() < 6. {
                        line(&p, o, b, 1., TEAL);
                    }
                }
                if self.project.grid {
                    p.circle_stroke(
                        cam.at(pos2((c.x / 12.).round() * 12., (c.y / 12.).round() * 12.)),
                        58. * z,
                        (1., BLUE),
                    );
                }
            }
            let val = if matches!(c.kind.as_str(), "input" | "toggle") && !self.prefs.reduced {
                ctx.animate_bool_with_time(Id::new(("switch", i)), val > 0., 0.09)
            } else {
                val
            };
            if c.kind == "encoder" && self.bench.held == Some((i, true)) {
                dot(&p, o, 48. * z, VIOLET.gamma_multiply(0.45));
            }
            part_art(
                &p,
                &self.tex,
                &c.kind,
                o,
                z,
                val,
                hot,
                c.rotation,
                finish(c),
                self.bench.held == Some((i, true)),
                c.side(),
            );
            let size = (13.2 * z).clamp(11., 20.);
            if z > 0.36 || hot || sel {
                let color = if hot || sel { TEAL } else { FG };
                let font = FontId::proportional(size.round());
                let title = fitted(&p, &c.label, font.clone(), (152. * z).max(64.));
                p.text(o + vec2(0., 73. * z.max(0.48)), MID, title, font, color);
            }
            if z > 0.53 {
                mono(
                    &p,
                    o + vec2(0., 73. * z + size * 1.46),
                    MID,
                    if out {
                        output_label(state)
                    } else {
                        c.readout()
                    },
                    size * 0.84,
                    DIM,
                )
            }
            if open
                || pan
                || terminal.is_some()
                || self.bench.wire_mode
                || !self.dialog.is_empty()
                || self.bench.drag.is_some()
            {
                continue;
            }
            let h = ui.interact(
                rec.intersect(r),
                ui.id().with(("part", i)),
                Sense::click_and_drag(),
            );
            if h.hovered() {
                ctx.set_cursor_icon(if self.bench.edit {
                    CursorIcon::Grab
                } else if analog(&c.kind) || c.kind == "encoder" {
                    CursorIcon::ResizeVertical
                } else {
                    CursorIcon::PointingHand
                })
            }
            h.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &c.label));
            if self.bench.edit && !self.live {
                if h.clicked() || h.drag_started_by(PointerButton::Primary) {
                    self.bench.pin = None;
                    self.bench.dismiss = false;
                    if !shift && !self.bench.selected.contains(&i) {
                        self.bench.selected.clear()
                    }
                    if !self.bench.selected.contains(&i) {
                        self.bench.selected.push(i)
                    }
                    self.bench.wire = None;
                    if h.drag_started() {
                        self.begin();
                        self.bench.was_inspected = ui.available_width() + 240.
                            < ctx.content_rect().width()
                                - if self.bench.library { 208. } else { 0. };
                        self.bench.moving = true
                    }
                }
                if h.dragged_by(PointerButton::Primary) {
                    for &n in &self.bench.selected {
                        let c = &mut self.project.parts[n];
                        c.more.insert("manual".into(), json!(true));
                        c.x += delta.x / z;
                        c.y += delta.y / z;
                    }
                }
            } else {
                self.manipulate(ui, &h, i)
            }
        }
        if up && self.bench.moving {
            if self.project.grid {
                for &n in &self.bench.selected {
                    let c = &mut self.project.parts[n];
                    c.x = (c.x / 12.).round() * 12.;
                    c.y = (c.y / 12.).round() * 12.;
                }
            }
            self.bench.moving = false;
        }
        let board_size = if seed {
            vec2(510., 180.)
        } else {
            vec2(550., 280.)
        };
        let background = r.contains(m)
            && !self.monitor.setup
            && !open
            && self.dialog.is_empty()
            && self.bench.drag.is_none()
            && self.bench.moving_point.is_none()
            && self.bench.pending.is_none()
            && self.bench.anchor.is_none()
            && !self.bench.wire_mode
            && part.is_none()
            && terminal.is_none()
            && hovered.is_none()
            && over_wire.is_none()
            && !Rect::from_center_size(cam.center, board_size * z).contains(m)
            && self.project.parts.iter().all(|c| {
                !Rect::from_center_size(cam.at(c.position()), vec2(107., 107.) * z).contains(m)
            });
        if background && !explicit_pan && !down && !right && !esc && !shift {
            if pressed {
                self.bench.canvas_press = Some((m, self.bench.pan));
            } else if !held {
                ctx.set_cursor_icon(CursorIcon::Grab);
            }
        }
        if let Some(j) = self.bench.drag {
            device(&p, &self.tex, TYPES[j], m, z, 0.5, true, 0.);
            if up {
                if r.contains(m) {
                    self.place(j, pt)
                }
                self.bench.drag = None
            }
        } else if !open && r.contains(m) && self.dialog.is_empty() {
            if right {
                self.bench.pin = hovered;
                self.bench.moving_point = None;
                self.bench.wire = if part.is_none() && hovered.is_none() {
                    over_wire
                } else {
                    None
                };
                if hovered.is_some() {
                    self.bench.selected.clear();
                }
                if let Some(i) = part.or(self.bench.wire.map(|w| w.0)) {
                    if !self.bench.selected.contains(&i) {
                        self.bench.selected = vec![i]
                    }
                } else if hovered.is_none() {
                    self.bench.selected.clear()
                }
                self.bench.menu = Some((m, Instant::now(), shift));
                self.bench.mark = false;
                self.bench.key_sector = None;
                self.bench.hot = None;
                ctx.request_repaint();
            }
            if self.bench.edit
                && !pan
                && !self.live
                && self.bench.moving_point.is_none()
                && ctx.input(|s| s.pointer.primary_pressed())
            {
                self.bench.dismiss = false;
                if let Some(w) = terminal {
                    self.bench.pin = None;
                    if let Some(n) = self.bench.anchor.take() {
                        self.begin();
                        if self.project.connect(w.0, w.1, &self.pins[n]) {
                            self.invalidate();
                        } else {
                            self.warn("Incompatible or occupied terminal");
                        }
                    } else {
                        self.bench.pending = Some(w);
                    }
                } else if let Some(n) = hovered.filter(|_| self.bench.pending.is_none()) {
                    if let Some(path) = self.bench.routes.wires.iter().find(|q| q.pad == n) {
                        self.bench.pending = Some(path.source)
                    } else {
                        self.bench.anchor = Some(n);
                    }
                } else if self.bench.canvas_press.is_none()
                    && part.is_none()
                    && hovered.is_none()
                    && self.bench.pending.is_none()
                {
                    self.bench.pin = None;
                    self.bench.wire = over_wire;
                    self.bench.selected = over_wire.map(|w| vec![w.0]).unwrap_or_default();
                }
            }
            if up && background && !pan && !shift && ctx.input(|s| s.pointer.primary_clicked()) {
                self.bench.pin = None;
                self.bench.wire = None;
                self.bench.selected.clear();
            }
            if up && self.bench.edit && !pan && !self.live {
                if let (Some((i, j)), Some(n)) = (self.bench.pending, hovered) {
                    self.begin();
                    if self.project.connect(i, j, &self.pins[n]) {
                        self.bench.pending = None;
                        self.invalidate()
                    } else {
                        self.warn("Incompatible or occupied terminal")
                    }
                }
            }
        }
        if r.contains(m) {
            if pan || down {
                ctx.set_cursor_icon(if down {
                    CursorIcon::Grabbing
                } else {
                    CursorIcon::Grab
                })
            } else if self.bench.pending.is_some() || terminal.is_some() || hovered.is_some() {
                ctx.set_cursor_icon(CursorIcon::Crosshair);
            }
        }
        if let Some(n) = hovered.filter(|_| !pan && !down && !held) {
            let mut t = self.pins[n].title();
            if let Some(w) = self.bench.routes.wires.iter().find(|w| w.pad == n) {
                let c = &self.project.parts[w.source.0];
                let level = if output(&c.kind) {
                    txt(&self.status_data()["controls"][&c.id]["value"])
                } else {
                    c.readout()
                };
                t += &format!("   {}  {}", c.label, level);
            }
            let text = p.layout(t, FontId::monospace(12.), FG, (r.width() - 32.).max(1.));
            let size = text.size() + vec2(20., 12.);
            let x = (m.x + 12.).min(r.right() - size.x - 6.).max(r.left());
            let y = if m.y - size.y - 8. < r.top() {
                m.y + 14.
            } else {
                m.y - size.y - 8.
            };
            let a = pos2(x, y.min(r.bottom() - size.y).max(r.top()));
            fill(&p, Rect::from_min_size(a, size), 5, EDGE);
            p.galley(a + vec2(10., 6.), text, FG)
        }
        if self.bench.pending.is_some() || r.width() > 840. && !held && !open && z < 1.2 {
            let hint = if self.bench.pending.is_some() {
                "Pick a highlighted pin    /    Esc cancels"
            } else if self.bench.edit {
                "Drag to move    /    Terminal to wire    /    Shift + click to group"
            } else {
                "Drag empty space to pan    ·    Right-click for actions    ·    F to fit"
            };
            label(
                &p,
                r.center_bottom() - vec2(0., 16.),
                MID,
                hint,
                12.5,
                if self.bench.pending.is_some() {
                    TEAL
                } else {
                    DIM
                },
            );
        }
        if let Some((origin, t, flat)) = self.bench.menu {
            self.radial(&ctx, r, cam, origin, t, flat, m, release)
        }
    }
    fn radial(
        &mut self,
        ctx: &Context,
        _r: Rect,
        cam: Camera,
        origin: Pos2,
        t: Instant,
        flat: bool,
        m: Pos2,
        release: bool,
    ) {
        let choices: &[&str] = if self.live {
            &["Inspect", "Fit", "Library", "Details"]
        } else if self.bench.pin.is_some() {
            &[
                "Connect",
                "Inspect",
                "Monitor",
                "Highlight",
                "Capabilities",
                "Disconnect",
            ]
        } else if self.bench.wire.is_some() {
            &[
                "Inspect",
                "Color",
                "Waypoint",
                "Reroute",
                "Wire",
                "Disconnect",
                "Delete",
            ]
        } else if self.bench.selected.len() > 1 {
            &["Copy", "Rotate", "Delete", "Fit"]
        } else if let Some(&i) = self.bench.selected.first() {
            if analog(&self.project.parts[i].kind) {
                &[
                    "Properties",
                    "Assign pin",
                    "Duplicate",
                    "Rename",
                    "Reset",
                    "Disconnect",
                    "Delete",
                ]
            } else {
                &["Inspect", "Wire", "Copy", "Rename", "Delete", "Rotate"]
            }
        } else {
            &[
                "Add pot", "Library", "Wire", "Inspect", "Fit", "Paste", "Grid",
            ]
        };
        let n = choices.len();
        let p = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("radial")));
        let o = menu_center(origin, ctx.content_rect());
        let mut hot = sector(m - o, n);
        if (m - origin).length() > 32. {
            self.bench.mark = true
        }
        let q = if self.prefs.reduced {
            1.
        } else {
            (t.elapsed().as_secs_f32() / 0.13).min(1.)
        };
        if q < 1. {
            ctx.request_repaint()
        }
        let rad = 141. * (0.92 + q * 0.08);
        if flat {
            hot = None
        } else {
            line(&p, origin, o, 1., TEAL);
            dot(&p, origin, 3., TEAL);
            dot(
                &p,
                o + vec2(0., 5.),
                rad + 7.,
                Color32::from_black_alpha(105),
            );
            dot(&p, o, rad + 3., rgb(0x0b0e10));
            dot(&p, o, rad, rgb(0x242a31));
            p.circle_stroke(o, rad, (1., rgb(0x424953)));
        }
        let keymove = ctx.input(|s| {
            if s.key_pressed(Key::ArrowDown) || s.key_pressed(Key::ArrowRight) {
                1
            } else if s.key_pressed(Key::ArrowUp) || s.key_pressed(Key::ArrowLeft) {
                -1
            } else {
                0
            }
        });
        if ctx.input(|s| s.pointer.delta() != Vec2::ZERO) {
            self.bench.key_sector = None;
        }
        if keymove != 0 {
            self.bench.key_sector = Some(
                (self.bench.key_sector.or(hot).unwrap_or(n - 1) as i32 + keymove)
                    .rem_euclid(n as i32) as usize,
            );
        }
        hot = self.bench.key_sector.or(hot);
        for (j, k) in choices.iter().enumerate() {
            let a = j as f32 * TAU / n as f32 - FRAC_PI_2;
            let d = TAU / n as f32;
            if flat {
                let row = Rect::from_min_size(
                    o + vec2(-83., j as f32 * 33. - n as f32 * 16.5),
                    vec2(166., 33.),
                );
                if row.contains(m) {
                    hot = Some(j)
                }
                fill(&p, row, 1, if hot == Some(j) { rgb(0x285751) } else { BAR });
                label(
                    &p,
                    row.left_center() + vec2(14., 0.),
                    LEFT,
                    format!("{}     {k}", j + 1),
                    14.,
                    FG,
                );
            } else {
                let active = self.bench.hot.or(hot) == Some(j);
                let ease = ctx.animate_bool_with_time(
                    Id::new(("sector", j)),
                    active,
                    if self.prefs.reduced { 0. } else { 0.10 },
                );
                let start = a - d / 2.;
                if ease > 0. {
                    let mut mesh = Mesh::default();
                    mesh.colored_vertex(o, rgb(0x205c55).gamma_multiply(ease));
                    for b in 0..=24 {
                        let angle = a + (b as f32 / 24. - 0.5) * d * (0.78 + 0.22 * ease);
                        mesh.colored_vertex(
                            o + Vec2::angled(angle) * rad,
                            rgb(0x205c55).gamma_multiply(ease),
                        );
                        if b > 0 {
                            mesh.add_triangle(0, b, b + 1)
                        }
                    }
                    p.add(mesh);
                    for b in 0..18 {
                        let v = Vec2::angled(start + d * b as f32 / 18.);
                        let w = Vec2::angled(start + d * (b + 1) as f32 / 18.);
                        line(&p, o + v * rad, o + w * rad, 2.5, TEAL.gamma_multiply(ease))
                    }
                }
                line(&p, o, o + Vec2::angled(start) * rad, 1.5, BG);
                let q = o + Vec2::angled(a) * (92. + ease * 2.);
                let color = if active {
                    TEAL
                } else if *k == "Delete" {
                    RED
                } else {
                    FG
                };
                glyph(
                    &p,
                    q - vec2(0., 10.),
                    match *k {
                        "Copy" | "Duplicate" | "Paste" => 14,
                        "Assign pin" => 19,
                        "Properties" | "Capabilities" => 16,
                        "Reset" | "Reroute" => 15,
                        "Disconnect" => 10,
                        "Grid" => 24,
                        "Fit" => 23,
                        "Color" | "Highlight" => 11,
                        "Monitor" => 2,
                        "Wire" | "Route" | "Connect" => 3,
                        "Delete" => 12,
                        "Inspect" | "Pot" | "Value" => 11,
                        "Rename" => 13,
                        "Library" => 1,
                        "Detach" => 10,
                        "Rotate" | "Undo" | "Redo" => 15,
                        _ => 9,
                    },
                    color,
                );
                label(&p, q + vec2(0., 11.), MID, k, 13., color);
            }
        }
        if !flat {
            dot(&p, o, 35., BG);
            p.circle_stroke(o, 35., (1., EDGE));
            glyph(&p, o, 10, DIM)
        }
        let key = ctx.input(|s| {
            [
                Key::Num1,
                Key::Num2,
                Key::Num3,
                Key::Num4,
                Key::Num5,
                Key::Num6,
                Key::Num7,
                Key::Num8,
            ]
            .iter()
            .position(|k| s.key_pressed(*k))
        });
        if ctx.input(|s| s.key_pressed(Key::Enter))
            || key.is_some()
            || ctx.input(|s| s.pointer.primary_released())
            || release && self.bench.mark
        {
            self.bench.menu = None;
            if let Some(j) = key.or(hot).filter(|j| *j < n) {
                self.act(choices[j], cam.inverse(origin))
            }
        }
    }
}
pub fn turn(a: Vec2, b: Vec2) -> f32 {
    if a.length() < 6. || b.length() < 6. {
        0.
    } else {
        let d = b.angle() - a.angle();
        d.sin().atan2(d.cos())
    }
}
pub fn menu_center(at: Pos2, r: Rect) -> Pos2 {
    let pad = Vec2::splat(149.).min(r.size() * 0.5);
    at.clamp(r.min + pad, r.max - pad)
}

// Text remains upright. Offset across the wire after a quarter-turn.
pub fn terminal_label_offset(d: Vec2) -> Vec2 {
    if d.y.abs() > d.x.abs() {
        d * 16. + vec2(10., 0.)
    } else {
        d * 19. - vec2(0., 8.)
    }
}
