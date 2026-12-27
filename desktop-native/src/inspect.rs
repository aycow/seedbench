use super::*;
fn head(ui: &mut Ui, name: &str) {
    ui.add_space(7.);
    ui.label(RichText::new(name).strong().size(16.));
    ui.add_space(3.);
}
fn split(ui: &mut Ui, name: &str, value: String, color: Color32) {
    ui.vertical(|ui| {
        ui.set_min_width(150.);
        ui.label(RichText::new(name).color(DIM).size(13.));
        ui.label(RichText::new(value).monospace().size(21.).color(color));
    });
}
fn external_memory(ui: &mut Ui, bank: &Value) {
    let x = &bank["external"];
    let active = num(&bank["cpu_data_bytes"]) > 0.;
    let placed = num(&bank["footprint"]) > 0.;
    section(ui, "External SDRAM");
    ui.colored_label(
        if active || placed { GOLD } else { DIM },
        if active {
            "CPU traffic observed"
        } else if placed {
            "ELF uses external storage"
        } else {
            "No external ELF allocation"
        },
    );
    ui.small("Functional mapping only. Startup and access timing are unverified.");
    for issue in items(&x["issues"]) {
        ui.colored_label(GOLD, txt(issue));
    }
    ui.collapsing("Access details", |ui| {
        if !items(&x["init_symbols"]).is_empty() {
            ui.small("Linked setup symbols do not prove initialization.")
                .on_hover_text(
                    items(&x["init_symbols"])
                        .iter()
                        .map(txt)
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
        }
        if x["reads"].is_null() {
            ui.small("No memory trace. Static placement can miss raw pointers and DMA.");
            return;
        }
        if x["coverage_limited"] == true {
            ui.colored_label(GOLD, "Touch coverage truncated");
        }
        for (label, key) in [
            ("Read ops", "reads"),
            ("Write ops", "writes"),
            ("Adjacent", "contiguous"),
            ("Same line", "same_line"),
            ("32 B lines", "distinct_lines"),
            ("Full lines", "full_lines"),
            ("Split ops", "line_splits"),
        ] {
            row(ui, label, txt(&x[key]), FG);
        }
        ui.small("CPU data only. Line locality does not measure cache hits or bus traffic.");
        if let Some(count) = x["count"].as_u64() {
            row(ui, "Last COUNT¹", count, FG);
            ui.small("¹ Last captured write. Verify clock, mode and refresh on the target.");
        } else {
            ui.small("No refresh write captured.");
        }
        if let Some(mode) = x["mode"].as_u64() {
            row(ui, "Mode word", format!("0x{mode:03X}"), FG);
        }
    });
}
fn chart(ui: &Ui, title: &str, r: Rect, rows: &[Value], key: &str, c: Color32) {
    let p = ui.painter();
    fill(p, r, 5, rgb(0x15191e));
    for i in 1..4 {
        let y = r.top() + r.height() * i as f32 / 4.;
        line(p, pos2(r.left(), y), pos2(r.right(), y), 1., EDGE);
    }
    let max = rows.iter().map(|v| num(&v[key])).fold(1., f32::max);
    let dx = r.width() / rows.len().max(1) as f32;
    for (i, v) in rows.iter().enumerate() {
        let h = num(&v[key]) * (r.height() - 8.) / max;
        let q = Rect::from_min_size(r.min + vec2(i as f32 * dx, 0.), vec2(dx, r.height()));
        let hit = ui.interact(q, ui.id().with((title, i)), Sense::hover());
        if hit.hovered() {
            fill(p, q, 1, STRONG);
        }
        hit.on_hover_text(if let Some(bucket) = v["range"].as_str() {
            format!("{bucket} instructions · {} callbacks", v[key])
        } else {
            format!("Callback {} · {} instructions", i + 1, v[key])
        });
        let a = r.left_bottom() + vec2(i as f32 * dx, -h);
        fill(
            p,
            Rect::from_min_size(a, vec2((dx - 1.5).max(0.6), h)),
            1,
            c.gamma_multiply(0.91),
        );
    }
}
pub(super) fn flame(ui: &mut Ui, folded: &Value) {
    let key = Id::new("frame-root");
    let focus = ui
        .ctx()
        .data(|m| m.get_temp::<String>(key))
        .unwrap_or_default();
    if !focus.is_empty() {
        ui.horizontal(|ui| {
            if ui.button("All stacks").clicked() {
                ui.ctx().data_mut(|d| d.remove::<String>(key));
            }
            ui.monospace(&focus);
        });
    }
    use std::collections::BTreeMap;
    fn draw(ui: &Ui, rect: Rect, data: &[(Vec<&str>, f32)], d: usize, total: f32) {
        if d >= 5 || rect.width() < 2. || total <= 0. {
            return;
        }
        let mut map = BTreeMap::new();
        for (chain, v) in data {
            if let Some(k) = chain.get(d) {
                map.entry(*k)
                    .or_insert_with(Vec::new)
                    .push((chain.clone(), *v));
            }
        }
        let mut x = rect.left();
        for (k, group) in map {
            let value = group.iter().map(|(_, n)| n).sum::<f32>();
            let w = rect.width() * value / total;
            let row = Rect::from_min_size(pos2(x, rect.bottom() - 23.), vec2(w, 22.));
            let p = ui.painter_at(row);
            fill(
                &p,
                row.shrink(0.6),
                2,
                [GOLD, TEAL, BLUE, VIOLET, RED][d].gamma_multiply(0.85),
            );
            if w > 4. {
                let hit = ui.interact(row, ui.id().with((d, x.to_bits(), k)), Sense::click());
                if hit.clicked() {
                    ui.ctx()
                        .data_mut(|m| m.insert_temp(Id::new("frame-root"), k.to_string()));
                }
                hit.on_hover_text(format!(
                    "{k}  ·  {value:.0} attributed instructions · Click to focus"
                ));
            }
            if w > 12.
                + p.layout_no_wrap(k.into(), FontId::proportional(12.), FG)
                    .size()
                    .x
            {
                label(&p, row.left_center() + vec2(6., 0.), LEFT, k, 12., BG);
            }
            draw(
                ui,
                Rect::from_min_max(pos2(x, rect.top()), row.right_top()),
                &group,
                d + 1,
                value,
            );
            x += w;
        }
    }
    let data: Vec<_> = items(folded)
        .iter()
        .filter_map(|v| {
            let (chain, n) = v.as_str()?.rsplit_once(' ')?;
            let mut names = chain.split(';').collect::<Vec<_>>();
            if !focus.is_empty() {
                let j = names.iter().position(|s| *s == focus)?;
                names.drain(..j);
            }
            Some((names, n.parse::<f32>().ok()?))
        })
        .collect();
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 115.), Sense::hover());
    draw(ui, r, &data, 0, data.iter().map(|(_, n)| n).sum());
}
impl Studio {
    pub fn inspect(&mut self, ui: &mut Ui) {
        if self.tab == 2 {
            self.performance_workspace(ui);
            return;
        }
        Frame::new().inner_margin(Margin::symmetric(21,15)).show(ui,|ui|{
ui.horizontal(|ui|{ui.heading(TABS[self.tab]);ui.separator();
ui.colored_label(DIM,if !self.profile.is_null(){"Cold capture   /   240 ms virtual   •   Reset pins"}else if self.tab==3{"ELF   /   Static layout"}else{"Separate cold boot   •   Stop before capture"});
ui.with_layout(Layout::right_to_left(Align::Center),|ui|{if ui.add_enabled_ui(!self.live&&self.ready&&self.busy.is_empty(),|ui|action(ui,if self.profile.is_null(){"Capture profile"}else{"Recapture"},true)).inner.clicked(){self.execute("profile")}});});
ui.add_space(12.);ui.separator();
if self.tab==3{self.memory(ui)}else if self.tab==4{self.debug(ui)}else if !self.profile.is_null(){self.performance(ui)}else{
ui.vertical_centered(|ui|{ui.add_space(100.);ui.heading("Instruction profile");ui.label("Capture a fresh boot to inspect callback work, interrupts and call stacks.");if let Some(speed)=self.status_data()["speed"].as_f64(){ui.colored_label(TEAL,format!("Current throughput   {speed:.3}×"));}});}
});
    }
    pub(super) fn performance(&mut self, ui: &mut Ui) {
        let speed = self.status_data()["speed"].clone();
        let d = &self.profile;
        let cpu = &d["cpu"];
        let audio = &d["audio"];
        let calls = items(&cpu["callbacks"]);
        let stats = &audio["callback_instructions"];
        SidePanel::right("irq").exact_width(274.).resizable(false).frame(panel()).show_inside(ui,|ui|{
head(ui,"Interrupt activity");
let list=items(&d["activity"]["interrupts"]);let peak=list.iter().map(|v|num(&v["entries"])).fold(1.,f32::max);
for v in list{row(ui,&txt(&v["name"]),txt(&v["entries"]),FG);let(r,_)=ui.allocate_exact_size(vec2(ui.available_width(),4.),Sense::hover());bar(ui.painter(),r,num(&v["entries"])/peak,TEAL);ui.add_space(9.);}
section(ui,"Audio callback");for k in ["min","mean","max"]{row(ui,k,format!("{:.1}",num(&stats[k])),VIOLET);}
row(ui,"Frames / block",txt(&audio["frames_per_block"]),FG);
row(ui,"Cycle budget",format!("{:.0}",num(&audio["theoretical_cycles_per_block"])),GOLD);
ui.add_space(5.);ui.colored_label(DIM,"The budget uses the configured clock. Executed instructions are not physical cycle measurements.");});
        ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                split(
                    ui,
                    "ARM instructions",
                    txt(&cpu["executed_instructions"]),
                    FG,
                );
                ui.separator();
                split(
                    ui,
                    "Virtual time",
                    format!("{:.2} ms", num(&cpu["virtual_ns"]) / 1e6),
                    FG,
                );
                ui.separator();
                split(ui, "Callbacks", calls.len().to_string(), VIOLET);
                ui.separator();
                split(
                    ui,
                    "Last audio speed",
                    speed
                        .as_f64()
                        .map(|s| format!("{s:.3}×"))
                        .unwrap_or("—".into()),
                    TEAL,
                );
            });
            ui.horizontal(|ui| {
                head(ui, "Callback history   /   instructions");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    head(ui, "Distribution   /   blocks");
                });
            });
            let (r, _) =
                ui.allocate_exact_size(vec2(ui.available_width() - 16., 112.), Sense::hover());
            let mut history = r;
            history.max.x = r.left() + r.width() * 0.72;
            chart(ui, "history", history, calls, "instructions", VIOLET);
            let low = num(&stats["min"]) as u64;
            let high = num(&stats["max"]) as u64;
            let stride = (high.saturating_sub(low) + 1).div_ceil(12);
            let mut bins = vec![0; ((high.saturating_sub(low)) / stride + 1) as usize];
            for v in calls {
                let n = v["instructions"].as_u64().unwrap_or(0);
                if let Some(b) = bins.get_mut((n.saturating_sub(low) / stride) as usize) {
                    *b += 1;
                }
            }
            let rows = bins
                .iter()
                .enumerate()
                .map(|(j, n)| {
                    let a = low + j as u64 * stride;
                    json!({"range":format!("{}–{}",a,(a+stride-1).min(high)),"count":n})
                })
                .collect::<Vec<_>>();
            chart(
                ui,
                "distribution",
                Rect::from_min_max(history.right_top() + vec2(16., 0.), r.max),
                &rows,
                "count",
                BLUE,
            );
            head(ui, "Call stacks    /    Attributed instructions");
            flame(ui, &d["folded"]);
            ui.horizontal(|ui| {
                head(ui, "Function hotspots");
                ui.add_space(16.);
                ui.add(TextEdit::singleline(&mut self.filter).hint_text("Filter symbols"));
            });
            let filter = self.filter.to_lowercase();
            for (i, v) in items(&cpu["functions"])
                .iter()
                .filter(|v| txt(&v["name"]).to_lowercase().contains(&filter))
                .enumerate()
            {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width() - 10., 21.), Sense::hover());
                let p = ui.painter();
                if i % 2 == 0 {
                    fill(p, r, 3, BAR)
                }
                let a = r.left_center();
                let w = r.width();
                label(
                    &p.with_clip_rect(Rect::from_min_size(r.min, vec2(w * 0.5, r.height()))),
                    a + vec2(7., 0.),
                    LEFT,
                    txt(&v["name"]),
                    13.5,
                    FG,
                );
                mono(
                    p,
                    a + vec2(w * 0.62, 0.),
                    RIGHT,
                    txt(&v["instructions"]),
                    12.,
                    FG,
                );
                mono(
                    p,
                    a + vec2(w * 0.77, 0.),
                    RIGHT,
                    format!("{} calls", txt(&v["calls"])),
                    12.,
                    DIM,
                );
                bar(
                    p,
                    Rect::from_center_size(a + vec2(w * 0.865, 0.), vec2(w * 0.135, 5.)),
                    num(&v["percent"]) / 100.,
                    TEAL,
                );
                mono(
                    p,
                    r.right_center() - vec2(4., 0.),
                    RIGHT,
                    format!("{:.1}%", num(&v["percent"])),
                    11.,
                    DIM,
                );
            }
        });
    }
    fn memory(&mut self, ui: &mut Ui) {
        let mem = if self.profile.is_null() {
            &self.mem
        } else {
            &self.profile["memory"]
        };
        let Some(banks) = mem["banks"].as_object() else {
            ui.label("Load an ELF to inspect memory.");
            return;
        };
        SidePanel::left("banks")
            .resizable(false)
            .exact_width(if ui.available_width() < 960. {
                212.
            } else {
                289.
            })
            .frame(panel())
            .show_inside(ui, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    if let Some(depth) = mem["stack"]["observed_depth"].as_f64() {
                        row(ui, "Stack ≥", bytes(depth as f32), GOLD);
                        ui.separator();
                    }
                    head(ui, "Memory regions");
                    for (k, v) in banks {
                        let n = num(&v["footprint"]);
                        let total = num(&v["capacity"]);
                        let (r, h) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 56.), Sense::click());
                        let p = ui.painter();
                        let selected = k == &self.bank;
                        if selected || h.hovered() {
                            fill(p, r, 5, SOFT)
                        }
                        label(
                            p,
                            r.min + vec2(9., 13.),
                            LEFT,
                            k,
                            14.,
                            if selected { TEAL } else { FG },
                        );
                        mono(
                            p,
                            r.right_top() + vec2(-9., 13.),
                            RIGHT,
                            format!("{:.2}%", n / total * 100.),
                            12.,
                            DIM,
                        );
                        bar(
                            p,
                            Rect::from_min_size(r.min + vec2(9., 26.), vec2(r.width() - 18., 4.)),
                            n / total,
                            if selected { TEAL } else { BLUE },
                        );
                        mono(
                            p,
                            r.left_bottom() + vec2(9., -13.),
                            LEFT,
                            format!("{}   /   {}", bytes(n), bytes(total)),
                            11.,
                            DIM,
                        );
                        if h.clicked() {
                            self.bank = k.clone();
                            self.filter.clear();
                        }
                    }
                    let ext = &mem["banks"]["SDRAM"];
                    if self.bank == "SDRAM"
                        || num(&ext["footprint"]) > 0.
                        || num(&ext["cpu_data_bytes"]) > 0.
                        || !items(&ext["external"]["issues"]).is_empty()
                    {
                        external_memory(ui, ext);
                    }
                    section(ui, "Stack observation");
                    let s = &mem["stack"];
                    if s.is_null() {
                        ui.label("Capture a profile to sample SP.");
                    } else {
                        row(ui, "Depth at least", bytes(num(&s["observed_depth"])), GOLD);
                        row(ui, "Samples", txt(&s["samples"]), FG);
                        row(
                            ui,
                            "Minimum SP",
                            format!("0x{:08X}", s["minimum_sp"].as_u64().unwrap_or(0)),
                            FG,
                        );
                    }
                });
            });
        Frame::new().inner_margin(14).show(ui, |ui| {
            let v = &mem["banks"][&self.bank];
            ui.horizontal_wrapped(|ui| {
                split(ui, &self.bank, bytes(num(&v["footprint"])), TEAL);
                for (k, l) in [
                    ("allocated", "Allocated"),
                    ("reserved", "Reserved"),
                    ("cpu_data_bytes", "CPU observed"),
                ] {
                    split(
                        ui,
                        l,
                        if v[k].is_null() {
                            "—".into()
                        } else {
                            bytes(num(&v[k]))
                        },
                        FG,
                    )
                }
            });
            head(ui, "Largest symbols   /   Relative area");
            let mut symbols = items(&mem["symbols"])
                .iter()
                .filter(|s| s["bank"] == self.bank && num(&s["size"]) > 0.)
                .collect::<Vec<_>>();
            symbols.sort_by(|a, b| num(&b["size"]).total_cmp(&num(&a["size"])));
            let (mut boxr, _) = ui.allocate_exact_size(
                vec2(
                    ui.available_width(),
                    (ui.available_height() * 0.36).clamp(120., 300.),
                ),
                Sense::hover(),
            );
            let whole = boxr;
            let mut remaining = symbols
                .iter()
                .take(22)
                .map(|s| num(&s["size"]))
                .sum::<f32>();
            for (i, s) in symbols.iter().take(22).enumerate() {
                let n = num(&s["size"]);

                if i % 5 == 0 {
                    let group = symbols[i..symbols.len().min(22).min(i + 5)]
                        .iter()
                        .map(|a| num(&a["size"]))
                        .sum::<f32>();
                    let width = boxr.width() * group / remaining;
                    boxr.max.x = boxr.min.x + width;
                }
                let group = symbols[i..symbols.len().min(22).min((i / 5 + 1) * 5)]
                    .iter()
                    .map(|a| num(&a["size"]))
                    .sum::<f32>();
                let mut r = boxr;
                r.max.y = r.min.y + r.height() * (n / group).min(1.);
                boxr.min.y = r.max.y;
                if i % 5 == 4 {
                    boxr = Rect::from_min_max(pos2(r.right(), whole.top()), whole.max);
                }
                remaining -= n;
                if r.width() < 3. || r.height() < 3. {
                    continue;
                }
                let p = ui.painter_at(r.shrink(1.));
                let c = [TEAL, BLUE, VIOLET, GOLD][i % 4];
                let name = txt(&s["display"]);
                fill(&p, r.shrink(1.), 3, c.gamma_multiply(0.33));
                if name == self.filter || ui.rect_contains_pointer(r) {
                    border(&p, r.shrink(1.), 3, c);
                }
                let mut y = 15.;
                if r.height() > 24.
                    && r.width()
                        > 20.
                            + p.layout_no_wrap(name.clone(), FontId::proportional(13.), FG)
                                .size()
                                .x
                {
                    label(&p, r.min + vec2(10., y), LEFT, &name, 13., FG);
                    y += 18.;
                }
                if r.height() > y + 8. && r.width() > 84. {
                    mono(&p, r.min + vec2(10., y), LEFT, bytes(n), 11., c)
                }
                if ui
                    .interact(r, Id::new(("tile", i)), Sense::click())
                    .on_hover_text(format!(
                        "{name}  ·  {}  ·  {}",
                        txt(&s["section"]),
                        bytes(n)
                    ))
                    .clicked()
                {
                    self.filter = name
                }
            }
            ui.horizontal(|ui| {
                head(ui, "Symbol inspection");
                ui.add(
                    TextEdit::singleline(&mut self.filter)
                        .desired_width((ui.available_width() - 65.).clamp(80., 280.))
                        .hint_text("Filter by name"),
                );
                if ui.button("Clear").clicked() {
                    self.filter.clear()
                }
            });
            let filter = self.filter.to_lowercase();
            symbols.retain(|s| txt(&s["display"]).to_lowercase().contains(&filter));
            ScrollArea::vertical().show_rows(ui, 22., symbols.len(), |ui, range| {
                for j in range {
                    let v = symbols[j];
                    let (r, h) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 22.), Sense::hover());
                    let p = ui.painter();
                    let name = txt(&v["display"]);
                    h.on_hover_text(&name);
                    if j % 2 == 0 {
                        fill(p, r, 3, BAR)
                    }
                    label(
                        &p.with_clip_rect(Rect::from_min_max(r.min, r.max - vec2(312., 0.))),
                        r.left_center() + vec2(6., 0.),
                        LEFT,
                        name,
                        13.5,
                        FG,
                    );
                    mono(
                        p,
                        r.right_center() - vec2(5., 0.),
                        RIGHT,
                        format!(
                            "{}     0x{:08X}     {:>12}",
                            txt(&v["section"]),
                            v["address"].as_u64().unwrap_or(0),
                            bytes(num(&v["size"]))
                        ),
                        12.,
                        DIM,
                    );
                }
            });
        });
    }
    fn debug(&mut self, ui: &mut Ui) {
        let key = Id::new("reg-filter");
        let mut search = ui
            .ctx()
            .data(|m| m.get_temp::<String>(key))
            .unwrap_or_default();
        let mut zero = ui
            .ctx()
            .data(|m| m.get_temp::<bool>(key.with("zero")))
            .unwrap_or(false);
        ui.horizontal_wrapped(|ui| {
            ui.add(
                TextEdit::singleline(&mut search)
                    .desired_width(300.)
                    .hint_text("Search controls, registers and IRQs"),
            );
            if !search.is_empty() && ui.button("Clear").clicked() {
                search.clear();
            }
            ui.checkbox(&mut zero, "Include zero registers");
        });
        ui.ctx().data_mut(|m| {
            m.insert_temp(key, search.clone());
            m.insert_temp(key.with("zero"), zero);
        });
        let needle = search.to_lowercase();
        let found = |s: &str| s.to_lowercase().contains(&needle);
        let state = self.status_data();
        SidePanel::right("io")
            .exact_width(292.)
            .resizable(false)
            .frame(panel())
            .show_inside(ui, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    for adc in [false, true] {
                        CollapsingHeader::new(if adc {
                            "ADC inputs"
                        } else {
                            "GPIO & indicators"
                        })
                        .default_open(true)
                        .show(ui, |ui| {
                            for c in &self.project.parts {
                                if analog(&c.kind) != adc
                                    || !found(&format!(
                                        "{} {} {}",
                                        c.label,
                                        c.id,
                                        c.wires
                                            .iter()
                                            .map(|w| w.pin.clone())
                                            .collect::<Vec<_>>()
                                            .join(" ")
                                    ))
                                {
                                    continue;
                                }
                                row(
                                    ui,
                                    &format!("{}    {}", c.label, c.wires[0].pin),
                                    if output(&c.kind) {
                                        txt(&state["controls"][&c.id]["value"])
                                    } else {
                                        c.readout()
                                    },
                                    if analog(&c.kind) { BLUE } else { TEAL },
                                )
                            }
                        });
                    }
                    ui.colored_label(
                        DIM,
                        "Commanded inputs and sampled outputs. Unobserved levels are blank.",
                    );
                    CollapsingHeader::new("Last stream or render")
                        .default_open(true)
                        .show(ui, |ui| {
                            for k in [
                                "instructions",
                                "pc",
                                "slots",
                                "tx_words",
                                "rx_words",
                                "tx_errors",
                                "rx_errors",
                                "adc_words",
                                "overruns",
                                "underruns",
                            ] {
                                row(ui, k, txt(&state["health"][k]), FG)
                            }
                        });
                    CollapsingHeader::new("Faults & diagnostics")
                        .default_open(!self.fault.is_empty())
                        .show(ui, |ui| {
                            ui.colored_label(RED, &self.fault);
                            for s in self.messages.iter().rev().take(6) {
                                ui.monospace(s);
                            }
                        });
                });
            });
        if !self.profile.is_null() {
            ScrollArea::vertical()
                .id_salt("regs")
                .max_height(ui.available_height() * 0.53)
                .show(ui, |ui| {
                    for group in ["sai", "dma", "dmamux", "clock"] {
                        if let Some(fields) = self.profile["devices"][group].as_object() {
                            CollapsingHeader::new(
                                RichText::new(format!(
                                    "{}    /    registers",
                                    group.to_uppercase()
                                ))
                                .color(if group == self.reg {
                                    TEAL
                                } else {
                                    FG
                                }),
                            )
                            .default_open(group == "sai")
                            .open(if search.is_empty() { None } else { Some(true) })
                            .show(ui, |ui| {
                                for (k, v) in fields {
                                    if (!zero && v.as_u64() == Some(0))
                                        || !found(&format!("{group} {k}"))
                                    {
                                        continue;
                                    }
                                    row(
                                        ui,
                                        k,
                                        if let Some(n) = v.as_u64() {
                                            format!("0x{n:08X}       {n:>12}")
                                        } else {
                                            txt(v)
                                        },
                                        TEAL,
                                    );
                                }
                            });
                        }
                    }
                });
            head(ui, "Interrupt timeline    /    Virtual time");
            let events = items(&self.profile["activity"]["timeline"])
                .iter()
                .filter(|v| found(&format!("{} {}", txt(&v["event"]), txt(&v["name"]))))
                .collect::<Vec<_>>();
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.), Sense::hover());
            fill(ui.painter(), r, 4, BAR);
            for e in &events {
                let x = r.left() + num(&e["virtual_ns"]) / 240e6 * r.width();
                let irq = e["event"] == "irq_enter";
                let y = if irq { 1. } else { -1. };
                line(
                    ui.painter(),
                    pos2(x, r.center().y),
                    pos2(x, r.center().y - 20. * y),
                    1.,
                    if irq { VIOLET } else { BLUE },
                )
            }
            ScrollArea::vertical()
                .id_salt("ev")
                .show_rows(ui, 20., events.len(), |ui, range| {
                    for j in range {
                        let v = &events[j];
                        row(
                            ui,
                            &format!(
                                "{:10.4} ms       {}      {}",
                                num(&v["virtual_ns"]) / 1e6,
                                txt(&v["event"]),
                                txt(&v["name"])
                            ),
                            format!("{} instructions", txt(&v["instruction"])),
                            FG,
                        )
                    }
                });
        } else {
            ui.colored_label(
                DIM,
                "Capture a profile for registers and interrupt history.",
            );
        }
    }
}
