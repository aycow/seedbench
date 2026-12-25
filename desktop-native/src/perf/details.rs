use super::*;
use plots::{bars, kpis};
pub(super) fn top(map: &Value) -> Vec<Value> {
    let mut v: Vec<_> = map
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, x)| json!({"name":k,"count":x}))
        .collect();
    v.sort_by_key(|x| std::cmp::Reverse(n(&x["count"])));
    v
}
fn timeline(r: &Value) -> &[Value] {
    items(&r["with_memory"]["timeline"])
}
fn set_ix(a: &mut Analyzer, idx: usize) {
    a.ix = idx;
    a.offset = idx.saturating_sub(4);
}
fn match_pc(f: &Value, x: &Value) -> bool {
    let p = n(&x["pc"]);
    let base = n(&f["pc"]);
    p >= base && p < base.saturating_add(n(&f["size"]).max(1))
}
fn nav(ui: &mut Ui, a: &mut Analyzer, r: &Value) {
    let rows = timeline(r);
    if rows.is_empty() {
        hint(ui, "No eligible timeline. Check Model → Evidence.");
        return;
    }
    a.ix = a.ix.min(rows.len() - 1);
    let x = &rows[a.ix];
    let prev = rows.iter().position(|y| y["slot"] == x["source"]);
    let next = rows.iter().position(|y| y["source"] == x["slot"]);
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(prev.is_some(), Button::new("‹ Producer"))
            .clicked()
        {
            set_ix(a, prev.unwrap())
        }
        if ui
            .add_enabled(next.is_some(), Button::new("Consumer ›"))
            .clicked()
        {
            set_ix(a, next.unwrap())
        }
        if ui
            .button(if a.sub == 3 {
                "Inspect assembly"
            } else {
                "Show pipeline"
            })
            .clicked()
        {
            a.sub = if a.sub == 3 { 4 } else { 3 };
            a.offset = a.ix.saturating_sub(4)
        }
        if ui.button("Copy instruction").clicked() {
            ui.ctx().copy_text(format!(
                "{:#010x}  {} {}",
                n(&x["pc"]),
                txt(&x["op"]),
                txt(&x["args"])
            ))
        }
        ui.monospace(format!(
            "#{}   {}  {}",
            x["slot"],
            txt(&x["op"]),
            txt(&x["args"])
        ));
    });
    ui.horizontal_wrapped(|ui| {
        hint(
            ui,
            format!(
                "Read {}    Write {}    Unit {}    Pair {}    {} {}",
                x["read"],
                x["write"],
                txt(&x["unit"]),
                txt(&x["pair"]),
                txt(&x["hazard"]),
                txt(&x["dependency"])
            ),
        );
    });
    kpis(
        ui,
        &[
            ("Issue", val(&x["issue"])),
            ("Complete", val(&x["complete"])),
            ("Dependency", val(&x["stall"])),
            ("Resource", val(&x["structural"])),
            ("Fetch", val(&x["fetch"])),
            ("Data", val(&x["data"])),
        ],
    );
}
impl Analyzer {
    pub(super) fn execution(&mut self, ui: &mut Ui, r: &Value) {
        tabs(
            ui,
            &mut self.sub,
            &[
                "Functions",
                "Function share",
                "Instruction mix",
                "Pipeline",
                "Assembly",
            ],
        );
        ui.add_space(7.);
        match self.sub {
            0 | 1 => {
                let flame = self.sub == 1;
                let all = items(&r["function_detail"]);
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.search)
                            .hint_text("Find a symbol or address")
                            .desired_width(220.),
                    );
                    choose(
                        ui,
                        "rank",
                        &mut self.order,
                        &[
                            "Observed slots",
                            "Modeled ticks",
                            "Callback slots",
                            "Data bytes",
                            "Calls",
                            "I misses",
                            "D misses",
                            "Focused slots",
                        ],
                    );
                    if !flame {
                        ui.checkbox(&mut self.extra, "Cache columns");
                    }
                    if ui.button("Reset").clicked() {
                        self.search.clear();
                        self.fn_sel.clear();
                        self.focus.clear();
                        self.order = 0;
                    }
                });
                let key = [
                    "slots",
                    "modeled_ticks",
                    "callback_slots",
                    "bytes",
                    "calls",
                    "i_misses",
                    "d_misses",
                    "focus_slots",
                ][self.order];
                let query = self.search.to_lowercase();
                let mut rows = all
                    .iter()
                    .filter(|x| {
                        query.is_empty()
                            || format!("{} {:08x}", txt(&x["name"]), n(&x["pc"]))
                                .to_lowercase()
                                .contains(&query)
                    })
                    .collect::<Vec<_>>();
                rows.sort_by_key(|x| std::cmp::Reverse(n(&x[key])));
                if rows.is_empty() {
                    hint(
                        ui,
                        "No matching symbols. Use the pipeline for direct instruction addresses.",
                    );
                    return;
                }
                if flame {
                    title(ui, "Execution by function");
                    hint(ui,"Flat exclusive attribution. Call nesting is unavailable in timing traces. Use Instruction profile for sampled stack navigation.");
                    if !self.focus.is_empty()
                        && ui
                            .button(format!("All functions  ›  {}", short(&self.focus)))
                            .clicked()
                    {
                        self.focus.clear();
                    }
                    let sum = rows.iter().map(|x| num(&x[key])).sum::<f32>().max(1.);
                    let (q, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 80.), Sense::hover());
                    fill(
                        ui.painter(),
                        q.shrink2(vec2(0., 21.)).translate(vec2(0., 21.)),
                        3,
                        STRONG,
                    );
                    label(
                        ui.painter(),
                        q.left_bottom() + vec2(12., -18.),
                        LEFT,
                        "Captured window",
                        14.,
                        FG,
                    );
                    let mut left = q.left();
                    for (i, x) in rows.iter().enumerate() {
                        let s = txt(&x["name"]);
                        if !self.focus.is_empty() && s != self.focus {
                            continue;
                        }
                        let w = if self.focus.is_empty() {
                            q.width() * num(&x[key]) / sum
                        } else {
                            q.width()
                        };
                        let rect = Rect::from_min_size(pos2(left, q.top()), vec2(w, 40.));
                        left += w;
                        if w < 1. {
                            continue;
                        }
                        let p = ui.painter_at(rect);
                        fill(&p, rect.shrink(0.5), 2, [TEAL, BLUE, GOLD][i % 3]);
                        label(
                            &p,
                            rect.left_center() + vec2(7., 0.),
                            LEFT,
                            short(&s),
                            14.,
                            BG,
                        );
                        if ui
                            .interact(rect, ui.id().with(i), Sense::click())
                            .on_hover_text(format!("{}   {}", s, val(&x[key])))
                            .clicked()
                        {
                            self.focus = s.clone();
                            self.fn_sel = s
                        }
                    }
                }
                let sel = rows
                    .iter()
                    .find(|x| x["name"] == self.fn_sel)
                    .copied()
                    .unwrap_or(rows[0]);
                plate(ui, ui.available_width(), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        title(ui, &small(&short(&txt(&sel["name"])), 58));
                        if ui.small_button("Copy symbol").clicked() {
                            ui.ctx().copy_text(txt(&sel["name"]))
                        }
                        if ui.small_button("Copy address").clicked() {
                            ui.ctx().copy_text(format!("{:#010x}", n(&sel["pc"])))
                        }
                        if let Some(i) = timeline(r).iter().position(|x| match_pc(sel, x)) {
                            if ui.small_button("Pipeline ›").clicked() {
                                self.sub = 3;
                                set_ix(self, i)
                            }
                        } else {
                            hint(ui, "Outside pipeline sample")
                        }
                    });
                    kpis(
                        ui,
                        &[
                            ("Exclusive slots", val(&sel["slots"])),
                            (
                                if r["callback_focus"].is_number() {
                                    "Focused slots"
                                } else {
                                    "Inside callbacks"
                                },
                                val(&sel[if r["callback_focus"].is_number() {
                                    "focus_slots"
                                } else {
                                    "callback_slots"
                                }]),
                            ),
                            ("Modeled ticks", val(&sel["modeled_ticks"])),
                            ("Bytes", val(&sel["bytes"])),
                            ("Calls", val(&sel["calls"])),
                        ],
                    );
                });
                hint(ui,"Ranked by selected metric   ·   Exclusive slots include conditional positions. Modeled ticks are incremental, not inclusive call costs.");
                ScrollArea::vertical()
                    .id_salt("funcs")
                    .max_height(490.)
                    .show_rows(ui, 27., rows.len() + 1, |ui, range| {
                        for i in range {
                            let (q, h) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 27.),
                                Sense::click(),
                            );
                            let head = i == 0;
                            let x = if head { sel } else { rows[i - 1] };
                            let name = txt(&x["name"]);
                            if !head && (h.hovered() || name == self.fn_sel) {
                                fill(ui.painter(), q, 4, STRONG)
                            }
                            let a = if self.extra {
                                ["I misses", "D misses"]
                            } else {
                                ["Calls", "Data B"]
                            };
                            let titles =
                                ["Symbol", "Address", "Slots", "Share", "Ticks", a[0], a[1]];
                            let values = [
                                short(&name),
                                format!("{:08x}", n(&x["pc"])),
                                val(&x["slots"]),
                                pct(num(&x["slots"]) / num(&r["coverage"]["slots"]).max(1.)),
                                val(&x["modeled_ticks"]),
                                val(&x[if self.extra { "i_misses" } else { "calls" }]),
                                val(&x[if self.extra { "d_misses" } else { "bytes" }]),
                            ];
                            for (j, t) in
                                [0.01, 0.35, 0.47, 0.58, 0.68, 0.79, 0.9].iter().enumerate()
                            {
                                let pos = q.left_center() + vec2(q.width() * t, 0.);
                                mono(
                                    &ui.painter_at(Rect::from_min_size(
                                        pos - vec2(0., 13.),
                                        vec2(q.width() * if j == 0 { 0.33 } else { 0.105 }, 27.),
                                    )),
                                    pos,
                                    LEFT,
                                    if head { titles[j] } else { &values[j] },
                                    13.,
                                    if head {
                                        DIM
                                    } else if j == 0 {
                                        TEAL
                                    } else {
                                        FG
                                    },
                                );
                            }
                            if head {
                                if h.clicked() {
                                    let j = ((h.interact_pointer_pos().unwrap_or_default().x
                                        - q.left())
                                        / q.width()
                                        * 10.) as usize;
                                    self.order = match j {
                                        6 | 7 => 1,
                                        8 => {
                                            if self.extra {
                                                5
                                            } else {
                                                4
                                            }
                                        }
                                        9 => {
                                            if self.extra {
                                                6
                                            } else {
                                                3
                                            }
                                        }
                                        _ => 0,
                                    }
                                }
                            } else if h.on_hover_text(&name).clicked() {
                                self.fn_sel = name
                            }
                        }
                    });
            }
            2 => {
                ui.columns(2, |c| {
                    let total = num(&r["coverage"]["slots"]);
                    title(&mut c[0], "Observed instruction classes");
                    bars(&mut c[0], &top(&r["instruction_mix"]), total, 22, "count");
                    title(&mut c[1], "Most frequent mnemonics");
                    bars(&mut c[1], items(&r["opcodes"]), total, 15, "count");
                });
                for k in ["passed", "failed", "unresolved"] {
                    amount(ui, &format!("IT  /  {k}"), val(&r["predicates"][k]))
                }
            }
            _ => {
                title(
                    ui,
                    if self.sub == 3 {
                        "Pipeline  /  modeled ticks"
                    } else {
                        "Assembly  /  executed positions"
                    },
                );
                nav(ui, self, r);
                let rows = timeline(r);
                if rows.is_empty() {
                    return;
                }
                let step = self.sub == 3;
                if r["callback_focus"].is_number() {
                    hint(
                        ui,
                        format!(
                            "Callback #{}   /   bounded instruction detail",
                            n(&r["callback_focus"]) + 1
                        ),
                    )
                }
                ui.horizontal_wrapped(|ui| {
                    ui.add(Slider::new(&mut self.offset, 0..=rows.len() - 1).text("Start"));
                    if step {
                        ui.add(Slider::new(&mut self.zoom, 0.25..=5.).text("Zoom"));
                        for (c, t) in [
                            (TEAL, "Execution"),
                            (GOLD, "Dependency"),
                            (BLUE, "Memory"),
                            (VIOLET, "Unit wait"),
                        ] {
                            ui.colored_label(c, t);
                        }
                    }
                    hint(ui, format!("{} positions in bounded sample", rows.len()));
                });
                self.offset = self.offset.min(rows.len() - 1);
                let origin = num(&rows[self.offset]["issue"]);
                let end = num(&rows[(self.offset + 15).min(rows.len() - 1)]["complete"]);
                let span = ((end - origin).max(16.) / self.zoom.max(0.25)).max(1.);
                let (rct, h) = ui
                    .allocate_exact_size(vec2(ui.available_width(), 530.), Sense::click_and_drag());
                let p = ui.painter_at(rct);
                let axis = rct.left() + rct.width() * 0.43;
                let unit = (rct.right() - axis - 38.) / span;
                let map = |x: f32| axis + (x - origin) * unit;
                if step {
                    for i in 0..=8 {
                        let v = origin + span * i as f32 / 8.;
                        let x = map(v);
                        line(
                            &p,
                            pos2(x, rct.top() + 22.),
                            pos2(x, rct.bottom()),
                            1.,
                            EDGE,
                        );
                        mono(
                            &p,
                            pos2(x, rct.top() + 9.),
                            MID,
                            format!("{v:.0}"),
                            12.,
                            DIM,
                        )
                    }
                } else {
                    mono(&p,rct.left_top(),Align2::LEFT_TOP,"  ADDRESS       ENCODING       INSTRUCTION                               CLASS      ISSUE → DONE",13.,DIM)
                }
                if h.hovered() {
                    let z = ui.input(|i| i.raw_scroll_delta.y);
                    if z != 0. && step {
                        self.zoom = (self.zoom * (z * 0.004).exp()).clamp(0.25, 5.);
                        ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
                    }
                }
                if h.dragged() {
                    let dx = ui.input(|i| i.pointer.delta().x);
                    self.offset = (self.offset as f32 - dx * 0.25)
                        .clamp(0., (rows.len() - 1) as f32)
                        .round() as usize;
                }
                let lanes = ui.painter_at(Rect::from_min_max(pos2(axis, rct.top()), rct.max));
                let mut target = None;
                for (i, x) in rows.iter().enumerate().skip(self.offset).take(18) {
                    let y = rct.top() + 37. + (i - self.offset) as f32 * 28.;
                    let row =
                        Rect::from_min_size(pos2(rct.left(), y - 13.), vec2(rct.width(), 26.));
                    let hov = h.hover_pos().is_some_and(|o| row.contains(o));
                    if i == self.ix || hov {
                        fill(&p, row, 3, if hov { STRONG } else { rgb(0x203c3a) })
                    }
                    if hov && h.clicked() {
                        target = Some(i)
                    }
                    let cmd = format!(
                        "{}{}  {}",
                        if x["suppressed"] == true {
                            "skip · "
                        } else {
                            ""
                        },
                        txt(&x["op"]),
                        txt(&x["args"])
                    );
                    let issue = num(&x["issue"]);
                    let fin = num(&x["complete"]);
                    if step {
                        let t = format!("{:08x}   {:7}  {}", n(&x["pc"]), txt(&x["unit"]), cmd);
                        mono(
                            &ui.painter_at(Rect::from_min_max(
                                row.min,
                                pos2(axis - 6., row.bottom()),
                            )),
                            row.left_center() + vec2(5., 0.),
                            LEFT,
                            t,
                            13.,
                            if i == self.ix { TEAL } else { FG },
                        );
                        let mut right = issue;
                        for (k, c) in [("structural", VIOLET), ("stall", GOLD), ("fetch", BLUE)] {
                            let left = right - num(&x[k]);
                            if left < right {
                                fill(
                                    &lanes,
                                    Rect::from_min_max(
                                        pos2(map(left), y - 3.),
                                        pos2(map(right), y + 3.),
                                    ),
                                    1,
                                    c,
                                )
                            }
                            right = left
                        }
                        let through = (fin - num(&x["data"])).max(issue);
                        fill(
                            &lanes,
                            Rect::from_min_max(
                                pos2(map(issue), y - 7.),
                                pos2(map(through).max(map(issue) + 3.), y + 7.),
                            ),
                            2,
                            if x["suppressed"] == true {
                                FAINT
                            } else if x["pair"] == true {
                                FG
                            } else {
                                TEAL
                            },
                        );
                        if fin > through {
                            fill(
                                &lanes,
                                Rect::from_min_max(
                                    pos2(map(through), y - 6.),
                                    pos2(map(fin), y + 6.),
                                ),
                                2,
                                BLUE,
                            )
                        }
                        if i == self.ix {
                            if let Some(j) = rows.iter().position(|z| z["slot"] == x["source"]) {
                                if j >= self.offset && j < i {
                                    let from = pos2(
                                        map(num(&rows[j]["complete"])),
                                        y - 28. * (i - j) as f32,
                                    );
                                    lanes.arrow(
                                        from,
                                        pos2(map(issue), y) - from,
                                        Stroke::new(1.8_f32, GOLD),
                                    );
                                }
                            }
                        }
                    } else {
                        let v = n(&x["code"]).to_le_bytes();
                        let b = v[..(n(&x["size"]) as usize).min(4)]
                            .iter()
                            .map(|b| format!("{b:02x}"))
                            .collect::<Vec<_>>()
                            .join(" ");
                        mono(
                            &p,
                            row.left_center() + vec2(8., 0.),
                            LEFT,
                            format!(
                                "{:08x}     {b:14}  {:40}  {:10} {} → {}",
                                n(&x["pc"]),
                                small(&cmd, 37),
                                txt(&x["kind"]),
                                val(&x["issue"]),
                                val(&x["complete"])
                            ),
                            13.,
                            FG,
                        )
                    }
                }
                if let Some(i) = target {
                    self.ix = i
                }
            }
        }
    }
    pub(super) fn memory(&mut self, ui: &mut Ui, r: &Value) -> Option<usize> {
        let mut go = None;
        tabs(
            ui,
            &mut self.sub,
            &[
                "Caches",
                "Set activity",
                "Regions",
                "Bus",
                "DMA",
                "SDRAM",
                "Scenarios",
            ],
        );
        ui.add_space(6.);
        let cd = &r["cache_detail"];
        let service = &r["device_service"];
        match self.sub {
            0 => {
                ui.columns(2, |cols| {
                    for (i, kind) in ["instruction", "data"].iter().enumerate() {
                        let ui = &mut cols[i];
                        let x = &r["cache"][*kind];
                        plate(ui, ui.available_width(), |ui| {
                            title(
                                ui,
                                if i == 0 {
                                    "Instruction cache"
                                } else {
                                    "Data cache"
                                },
                            );
                            hint(
                                ui,
                                if i == 0 {
                                    "16 KiB    /    2-way    /    32 B lines"
                                } else {
                                    "16 KiB    /    4-way    /    32 B lines"
                                },
                            );
                            let tot = num(&x["hits"]) + num(&x["misses"]);
                            let hit = num(&x["hits"]) / tot.max(1.);
                            kpis(
                                ui,
                                &[
                                    ("Hit rate", if tot > 0. { pct(hit) } else { "—".into() }),
                                    ("Hits", val(&x["hits"])),
                                    ("Misses", val(&x["misses"])),
                                ],
                            );
                            let (q, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 6.),
                                Sense::hover(),
                            );
                            bar(ui.painter(), q, hit, TEAL);
                            for key in [
                                "fills",
                                "unique_lines",
                                "evictions",
                                "writebacks",
                                "bypass",
                                "maintenance",
                                "set_pressure",
                                "dirty_invalidations",
                                "conflict_candidates",
                                "capacity_or_policy",
                            ] {
                                amount(ui, &key.replace('_', " "), val(&x[key]))
                            }
                        });
                    }
                });
                title(ui, "Misses by function");
                let a = items(&cd["misses_by_function"]);
                bars(ui, a, a.iter().map(|v| num(&v["count"])).sum(), 6, "count");
            }
            1 => {
                ui.horizontal_wrapped(|ui| {
                    tabs(ui, &mut self.cache, &["Instruction", "Data"]);
                    choose(
                        ui,
                        "set-mode",
                        &mut self.metric,
                        &[
                            "Accesses",
                            "Misses",
                            "Occupancy",
                            "Evictions",
                            "Dirty activity",
                        ],
                    )
                });
                let k = if self.cache == 0 { "i" } else { "d" };
                let key =
                    ["accesses", "misses", "occupancy", "evictions", "writebacks"][self.metric];
                let v = items(&cd[format!("{k}_{key}")]);
                if v.is_empty() {
                    hint(
                        ui,
                        "Set-level observations for this metric are unavailable.",
                    );
                    return go;
                }
                let max = v.iter().map(num).fold(1., f32::max);
                hint(
                    ui,
                    format!(
                        "{} modeled sets   /   {key}   /   0 – {max:.0}   /   full capture",
                        v.len()
                    ),
                );
                let cols = 32;
                let w = ((ui.available_width() - 20.) / cols as f32).min(53.);
                let (rect, _) = ui.allocate_exact_size(
                    vec2(ui.available_width(), w * v.len().div_ceil(cols) as f32),
                    Sense::hover(),
                );
                for (i, x) in v.iter().enumerate() {
                    let q = Rect::from_min_size(
                        rect.min + vec2((i % cols) as f32, (i / cols) as f32) * w,
                        Vec2::splat(w),
                    )
                    .shrink(2.);
                    let t = (num(x) / max).sqrt();
                    fill(
                        ui.painter(),
                        q,
                        3,
                        if t == 0. {
                            SOFT
                        } else {
                            TEAL.gamma_multiply(0.3 + 0.7 * t)
                        },
                    );
                    if w > 33. {
                        mono(
                            ui.painter(),
                            q.center(),
                            MID,
                            i,
                            11.,
                            if t > 0.5 { BG } else { DIM },
                        )
                    }
                    ui.interact(q, ui.id().with(("set", i)), Sense::hover())
                        .on_hover_text(format!("Set {i}   ·   {} {key}", val(x)));
                }
                title(ui, "Misses by object   /   all sets");
                let v = items(&cd["misses_by_object"]);
                bars(ui, v, v.iter().map(|x| num(&x["count"])).sum(), 5, "count");
            }
            2 => {
                ui.horizontal(|ui| {
                    title(ui, "Memory hierarchy");
                    if ui.button("Open allocation map  ›").clicked() {
                        go = Some(3)
                    }
                });
                hint(ui,"Observed CPU data and modeled instruction demand. For ELF allocations use Memory.");
                Grid::new("regs")
                    .striped(true)
                    .min_col_width(84.)
                    .show(ui, |ui| {
                        for k in [
                            "Region",
                            "Capacity",
                            "Reads",
                            "Writes",
                            "CPU bytes",
                            "Fetch B",
                            "DMA B",
                            "Data ticks",
                        ] {
                            ui.strong(k);
                        }
                        ui.end_row();
                        for (k, cap) in [
                            ("ITCM", "64 KiB"),
                            ("DTCM", "128 KiB"),
                            ("Flash", "128 KiB"),
                            ("AXI", "512 KiB"),
                            ("SRAM1", "128 KiB"),
                            ("SRAM2", "128 KiB"),
                            ("SRAM3", "32 KiB"),
                            ("SRAM4", "64 KiB"),
                            ("Backup", "4 KiB"),
                            ("SDRAM", "64 MiB"),
                            ("QSPI", "8 MiB"),
                            ("MMIO", "—"),
                            ("PPB", "—"),
                        ] {
                            let d = &r["traffic"][format!("CPU/{k}")];
                            ui.colored_label(TEAL, k);
                            ui.label(cap);
                            for v in [
                                &d["reads"],
                                &d["writes"],
                                &d["bytes"],
                                &r["paths"][format!("I/{k}")]["bytes"],
                                &r["paths"][format!("DMA1/{k}")]["bytes"],
                                &r["paths"][format!("D/{k}")]["service"],
                            ] {
                                ui.monospace(val(v));
                            }
                            ui.end_row();
                        }
                    });
                title(ui, "Observed bytes by object");
                bars(
                    ui,
                    items(&r["by_symbol"]),
                    r["traffic"]
                        .as_object()
                        .into_iter()
                        .flatten()
                        .filter(|(k, _)| k.starts_with("CPU"))
                        .map(|(_, v)| num(&v["bytes"]))
                        .sum(),
                    10,
                    "count",
                );
            }
            3 | 4 => {
                let dma = self.sub == 4;
                let f = &r["fabric"];
                title(
                    ui,
                    if dma {
                        "DMA transfers   /   inferred"
                    } else {
                        "Bus transactions   /   modeled"
                    },
                );
                if dma {
                    kpis(
                        ui,
                        &[
                            ("Transfers", val(&r["dma"]["digest"]["transactions"])),
                            ("Count gaps", val(&r["dma"]["gaps"])),
                            ("Wait ticks", val(&f["dma_wait"])),
                            ("Unpriced", val(&service["dma_unknown"])),
                        ],
                    );
                } else {
                    kpis(
                        ui,
                        &[
                            ("Requests", val(&f["access_count"])),
                            ("CPU wait", val(&f["cpu_wait"])),
                            ("DMA wait", val(&f["dma_wait"])),
                            ("Unpriced", val(&service["total_unknown"])),
                        ],
                    );
                }
                hint(ui,"Unpriced device response can delay publication. Minimum bus occupancy excludes unknown waits.");
                let a = if dma {
                    items(&r["dma"]["inferred_examples"])
                } else {
                    items(&f["examples"])
                };
                hint(
                    ui,
                    if dma {
                        "Stream     RAM             Peripheral         Bytes    Remaining    Virtual ns"
                    } else {
                        "Master        Region       Address          Bytes      Request    Start      End       Wait    Policy"
                    },
                );
                ScrollArea::vertical().max_height(250.).id_salt("transfers").show_rows(ui,25.,a.len(),|ui,range|{
 for i in range{let x=&a[i];
 let s=if dma{format!("{}   {:08x}   {}   {:08x}     {:4} B      NDTR {:4}      {} ns",x["stream"],n(&x["memory"]),if x["write_to_ram"]==true{"←"}else{"→"},n(&x["peripheral"]),val(&x["width"]),val(&x["ndtr"]),val(&x["ns"]))}else{format!("{:8}   {:8}  {:08x}      {:5}    {:8} {:8} {:8} {:8}    {} {}",txt(&x["master"]),txt(&x["region"]),n(&x["address"]),val(&x["bytes"]),val(&x["request"]),val(&x["start"]),val(&x["finish"]),val(&x["wait"]),txt(&x["ordering"]),if x["response_unknown"]==true{" + ?"}else{""})};
 if ui.selectable_label(self.ix==i,RichText::new(s).monospace()).clicked(){self.ix=i}
 }
 });
                if let Some(x) = a.get(self.ix) {
                    ui.monospace(x.to_string());
                }
                title(ui, "Link demand   /   theoretical ceilings");
                for (k, x) in r["paths"].as_object().into_iter().flatten() {
                    amount(
                        ui,
                        k,
                        format!(
                            "{} B     {} beats     {} ticks     {} B/s",
                            val(&x["bytes"]),
                            val(&x["beats"]),
                            val(&x["service"]),
                            val(&x["ceiling_bytes_s"])
                        ),
                    )
                }
                if ui.button("Inspect registers  ›").clicked() {
                    go = Some(4)
                }
            }
            5 => {
                let x = &r["external"];
                title(ui, "SDRAM   /   row locality");
                kpis(
                    ui,
                    &[
                        ("Row hits", val(&x["hits"])),
                        ("Cold rows", val(&x["closed"])),
                        ("Conflicts", val(&x["conflicts"])),
                        ("Bursts", val(&x["bursts"])),
                        ("Refreshes", val(&x["refreshes"])),
                    ],
                );
                for key in ["recovery", "changes"] {
                    amount(ui, key, val(&x[key]))
                }
                for key in ["reads", "writes", "bytes"] {
                    amount(ui, key, val(&r["traffic"]["CPU/SDRAM"][key]))
                }
                amount(
                    ui,
                    "Assumed clock",
                    format!("{} MHz", num(&r["scenario"]["sdclk_hz"]) / 1e6),
                );
                amount(
                    ui,
                    "Estimated service ticks",
                    val(&r["paths"]["D/SDRAM"]["service"]),
                );
                amount(
                    ui,
                    "Counter interval",
                    format!(
                        "{} µs",
                        val(&r["configuration"]["refresh_us_assuming_sdclk"])
                    ),
                );
                hint(ui,"The candidate device needs a 7.8125 µs average refresh. Counter timing depends on the clock and fitted part. Verify both on the board before changing firmware.");
            }
            _ => {
                title(ui, "Cache scenarios");
                hint(ui,"Observed CCR is virtual. Renode filters instruction cache enable. Cold starts empty and retains lines between callbacks.");
                self.sensitivity(ui, r, true);
                title(ui, "Cache state across completed callbacks");
                for x in items(&cd["per_callback"]).iter().take(100) {
                    amount(
                        ui,
                        &format!("Callback {}", n(&x["callback"]) + 1),
                        format!("I misses {}     D misses {}", x["i_misses"], x["d_misses"]),
                    )
                }
            }
        }
        go
    }
}
