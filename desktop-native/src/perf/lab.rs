//! Opt-in native test driver. Only reads commands when launched with --perf-qa.
//! Uses the same workspace, process supervisor, and renderer as interactive sessions.
use super::*;
use std::fs;
pub(super) struct Lab {
    root: PathBuf,
    soak: Option<soak::Soak>,
    interval_us: Vec<u64>,
    previous: Instant,
    start: Instant,
    step: usize,
    commands: Vec<Value>,
    stage: u8,
    then: Instant,
    log: Vec<Value>,
    frames: Vec<u64>,
    last: Instant,
}
impl Studio {
    // Deliver scripted pointer events through egui, without moving the system pointer.
    pub(crate) fn test_pointer(&self, input: &mut eframe::egui::RawInput) {
        let Some(l) = &self.analysis.lab else { return };
        let Some(x) = l.commands.get(l.step) else {
            return;
        };
        if x["op"] != "pointer" {
            return;
        }
        // A background QA window loses OS focus. Keep the synthetic drag in one focused viewport.
        input.focused = true;
        let pos = pos2(num(&x["x"]), num(&x["y"]));
        input.events.push(eframe::egui::Event::PointerMoved(pos));
        if let Some(pressed) = x["down"].as_bool() {
            input.events.push(eframe::egui::Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::default(),
            });
        }
    }
    pub(crate) fn perf_test(&mut self, ctx: &Context, t: Instant) {
        let now = Instant::now();
        let mut l = self.analysis.lab.take().unwrap_or_else(|| {
            let mut soak = (self.qa.mode == "--m30-soak").then(soak::Soak::new);
            let (root, commands) = if let Some(s) = &mut soak {
                (s.root.clone(), s.commands())
            } else {
                let root =
                    PathBuf::from(std::env::var_os("DAISY_ANALYSIS_QA").expect("QA directory"));
                let commands =
                    serde_json::from_slice(&fs::read(root.join("commands.json")).unwrap()).unwrap();
                (root, commands)
            };
            Lab {
                soak,
                interval_us: vec![],
                previous: t,
                root,
                start: now,
                step: 0,
                commands,
                stage: 0,
                then: now,
                log: vec![],
                frames: vec![],
                last: now,
            }
        });
        if let Some(s) = &mut l.soak {
            s.draw(t);
            if l.step >= l.commands.len() {
                if l.start.elapsed().as_secs() < s.seconds {
                    s.cycle += 1;
                    l.step = 0;
                    l.commands = s.commands();
                } else {
                    s.save(l.step, self, true);
                }
            }
        }
        let dt = l.then.elapsed().as_secs_f32();
        let a = &mut self.analysis;
        if l.soak.is_none()
            && l.frames.len() < 150000
            && std::env::var_os("DAISY_SOAK_LOG").is_none()
        {
            l.interval_us
                .push(t.saturating_duration_since(l.previous).as_micros() as u64);
            l.previous = t;
            l.frames.push(t.elapsed().as_micros() as u64);
        }
        let Some(x) = l.commands.get(l.step) else {
            let _ = fs::write(
                l.root.join("frames.json"),
                json!({"ui_us":l.frames,"interval_us":l.interval_us,"gpu":self.qa.gpu(),"elapsed":l.start.elapsed().as_secs_f64()}).to_string(),
            );
            ctx.send_viewport_cmd(ViewportCommand::Close);
            self.analysis.lab = Some(l);
            return;
        };
        let op = x["op"].as_str().unwrap_or_default();
        let mut next = true;
        match op {
            "ready" => next = self.ready,
            "edit-mode" => self.bench.edit = x["edit"] == true,
            "fw" => self.example(x["name"].as_str().unwrap()),
            "audio-setup" => {
                self.tab = 1;
                self.monitor.setup = x["show"] == true;
                self.monitor.live_input = x["instrument"] == true;
                self.monitor.armed = false;
            }
            "pause-preview" => self.job(json!({"op":"pause"})),
            "file-position" => {
                if !self.live {
                    self.monitor.offset = x["offset"].as_u64().unwrap_or(0);
                    self.audio.cursor = self.monitor.offset as f32;
                }
            }
            "load" => {
                self.monitor.policy = match x["policy"].as_str() {
                    Some("interactive") => "interactive",
                    Some("safe") => "safe",
                    _ => "manual",
                };
                self.monitor.live_input = false;
                self.monitor.looping = x["loop"] != false;
                let file = PathBuf::from(txt(&x["path"]));
                self.load(
                    Project {
                        name: file
                            .file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                        firmware: file
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                        audio: x["clip"]
                            .as_str()
                            .and_then(|p| {
                                PathBuf::from(p)
                                    .file_name()
                                    .map(|s| s.to_string_lossy().into_owned())
                            })
                            .unwrap_or_else(|| "demo".to_owned()),
                        frames: x["frames"].as_u64().unwrap_or(512).clamp(32, 4096) as u32,
                        blocks: x["blocks"].as_u64().unwrap_or(4).clamp(1, 16) as u32,
                        parts: if x["panel"] == true {
                            Project::default().parts
                        } else {
                            vec![]
                        },
                        ..Project::default()
                    },
                    file.to_string_lossy().into_owned(),
                    x["clip"].as_str().unwrap_or("demo").to_owned(),
                )
            }
            "live" => self.execute(if self.live { "stop" } else { "start" }),
            "encoder" => {
                if let Some(i) = self.project.parts.iter().position(|p| p.kind == "encoder") {
                    self.control(
                        i,
                        json!(x["value"].as_i64().unwrap_or(1).clamp(-1, 1)),
                        false,
                    );
                }
            }
            "control" => self.control(
                0,
                json!(x["value"].as_f64().unwrap_or(0.64).clamp(0., 1.)),
                false,
            ),
            "wait" => next = dt > num(&x["s"]) && a.flight.is_none() && self.busy.is_empty(),
            "peak" => {
                if let Some(series) = a.current.as_ref().and_then(|r| r.series.as_ref()) {
                    a.ws.jump(series.peak);
                }
            }
            "capture" => {
                a.ws.legacy = x["legacy"] == true;
                a.preset = (n(&x["preset"]) as usize).min(3);
                if a.preset == 3 {
                    a.ws.observe = n(&x["observe"]).clamp(1, 30000) as u32;
                    a.ws.samples = n(&x["samples"]).clamp(1, 64) as u32;
                    a.ws.duration = n(&x["duration_ms"]).clamp(1, 60000) as u32;
                    a.ws.scope = usize::from(x["scope"] == "service");
                }
                self.tab = 2;
                self.request_analysis(ctx)
            }
            "cancel" => {
                distribution::mark("analysis-cancel-request");
                a.cancel()
            }
            "reject-trace" => {
                // Exercise the real worker's corruption path in the QA job directory.
                let invalid = l.root.join("incomplete.dtrace");
                if let Ok(mut f) = fs::File::create_new(&invalid) {
                    use std::io::Write;
                    f.write_all(b"DTRACE1\\n").unwrap();
                    a.start(Work::Run(json!({"schema":1,"trace":invalid}), false), ctx);
                }
            }
            "bounded" => {
                a.use_bounded();
                self.request_analysis(ctx);
            }
            "close-report" => a.close_run(),
            "project" => self.job(json!({"op":"open","path":txt(&x["path"])})),
            "reconnect" => {
                if self.local.failed {
                    self.bridge = Bridge::new(ctx.clone());
                    self.local.failed = false;
                    self.restart = false;
                    self.bridge.send(json!({"op":"info"}));
                    self.job(json!({"op":"image","firmware":self.artifact}));
                } else {
                    next = false;
                }
            }
            "focus" => {
                if let Some(tr) = a.current.as_ref().and_then(|x| x.trace.clone()) {
                    a.start(
                        Work::Run(
                            json!({"schema":1,"trace":tr,"focus":1,"sensitivity":false}),
                            true,
                        ),
                        ctx,
                    )
                }
            }
            "save" => a.start(
                Work::Save(a.current.clone().unwrap(), "Local validation".into(), true),
                ctx,
            ),
            "history" => a.start(Work::List, ctx),
            "remove" => {
                if let Some((id, _)) = a.history.first() {
                    a.start(Work::Remove(id.clone()), ctx)
                }
            }
            "open" => a.start(
                Work::Load(l.root.join(txt(&x["name"])), x["alt"] == true),
                ctx,
            ),
            "export-summary" => {
                if let Some(r) = &a.current {
                    a.start(
                        Work::Write(
                            l.root.join(format!("summary-{}.json", n(&x["id"]))),
                            r.data.clone(),
                        ),
                        ctx,
                    );
                }
            }
            "export" => {
                if let Some(r) = &a.current {
                    let mut report = l.root.join("export.json");
                    if let Some(id) = x["id"].as_u64() {
                        if let Some(trace) = &r.trace {
                            let mut f =
                                fs::File::create_new(l.root.join(format!("trace-{id}.dtrace")))
                                    .unwrap();
                            std::io::copy(&mut fs::File::open(trace).unwrap(), &mut f).unwrap();
                        }
                        report = l.root.join(format!("report-{id}.json"));
                    }
                    a.start(Work::Write(report, r.data.clone()), ctx)
                }
            }
            "replay" => a.start(
                Work::Run(
                    json!({"schema":1,"trace":x["path"],"sensitivity":x["sensitivity"]==true}),
                    false,
                ),
                ctx,
            ),
            "place" => {
                a.source = "history".into();
                let mut p = profile();
                p["relocate"] = json!({"symbol":"history","to":536870912});
                a.replay(ctx, p)
            }
            "stress" => {
                let i = l.last.elapsed().as_secs_f64();
                next = dt >= num(&x["s"]);
                if i > 0.065 || x["continuous"] == true {
                    l.last = Instant::now();
                    let j = (dt * 12.) as usize;
                    if let Some(s) = a.current.as_ref().and_then(|r| r.series.as_ref()) {
                        a.ws.page = j % 6;
                        a.ws.pane = 0;
                        a.ws.inspect = j % 12;
                        a.ws.selected = j % s.points.len().max(1);
                    }
                    self.tab = if j % 4 == 0 { 0 } else { 2 };
                    a.page = 1;
                    a.sub = 3;
                    a.ix = j % 36;
                    a.offset = j % 25;
                    a.zoom = 0.8 + 0.2 * (j % 8) as f32;
                }
            }
            "view" => {
                self.tab = x["tab"].as_u64().unwrap_or(2) as usize;
                a.open(n(&x["page"]) as usize, n(&x["sub"]) as usize);
                if a.current.as_ref().is_some_and(|r| r.series.is_some()) {
                    a.trace_view = x["legacy"] == true;
                    if !a.trace_view {
                        a.ws.page = a.page.min(5);
                        a.ws.pane = a.sub;
                        a.page = 0;
                        a.ws.inspect = n(&x["ix"]) as usize;
                        a.ws.focus = n(&x["ix"]) as usize;
                        let limit = a
                            .current
                            .as_ref()
                            .and_then(|r| r.series.as_ref())
                            .map(|s| s.points.len())
                            .unwrap_or(0)
                            .saturating_sub(1);
                        a.ws.selected = (n(&x["selected"]) as usize).min(limit);
                        a.ws.axis = (n(&x["axis"]) as usize).min(2);
                        a.ws.unit = (n(&x["unit"]) as usize).min(2);
                        a.ws.pinned = x["pin"].as_u64().map(|x| (x as usize).min(limit));
                        if x["range"].is_array() {
                            let lo = (n(&x["range"][0]) as usize).min(limit);
                            let hi = (n(&x["range"][1]) as usize).clamp(lo, limit);
                            a.ws.range = Some((lo, hi));
                        } else {
                            a.ws.range = None;
                        }
                    }
                }
                a.ix = n(&x["ix"]) as usize;
                a.selected = n(&x["selected"]) as usize;
                a.drawer = n(&x["drawer"]) as usize;
                if let Some(k) = x["preset"].as_u64() {
                    a.preset = k.min(3) as usize;
                }
                a.metric = n(&x["metric"]) as usize;
                if let Some(s) = x["source"].as_str() {
                    a.source = s.into()
                }
                if let Some(s) = x["symbol"].as_str() {
                    a.fn_sel = s.into()
                }
            }
            "resize" => {
                let dpi = num(&x["dpi"]);
                if dt < 0.10 {
                    ctx.set_pixels_per_point(dpi)
                } else {
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(
                        vec2(num(&x["w"]), num(&x["h"])) / dpi,
                    ));
                }
                next = dt > 0.23;
            }
            "until" => next = l.start.elapsed().as_secs_f32() >= num(&x["s"]),
            "save-project" | "write-wav" => {
                let id = x["id"].as_u64().unwrap();
                let (kind, extension) = if op == "save-project" {
                    ("save", "daisy")
                } else {
                    ("export", "wav")
                };
                self.path = l
                    .root
                    .join(format!("sample-{id}.{extension}"))
                    .to_string_lossy()
                    .into_owned();
                self.accept_path(kind);
            }
            "delay" | "idle" => next = dt > num(&x["s"]),
            "phase" => {
                next = a.flight.as_ref().is_none_or(|f| f.phase == txt(&x["name"])) || dt > 45.
            }
            "repeat" => {
                if l.stage % 2 == 0 {
                    if l.stage < 100 && a.flight.is_none() {
                        if l.stage > 0 {
                            l.log.push(json!({"cycle":l.stage/2,"recovery_ms":l.last.elapsed().as_millis(),"kept":a.current.is_some(),"status":a.message}));
                        }
                        let path = x["path"].clone();
                        a.start(
                            Work::Run(json!({"schema":1,"trace":path,"sensitivity":true}), false),
                            ctx,
                        );
                        l.stage += 1;
                        l.last = Instant::now();
                    }
                } else if l.last.elapsed().as_millis() > 180 {
                    a.cancel();
                    l.stage += 1;
                    l.last = Instant::now();
                }
                next = l.stage == 100 && a.flight.is_none();
                if next {
                    l.log.push(json!({"cycle":50,"recovery_ms":l.last.elapsed().as_millis(),"kept":a.current.is_some(),"status":a.message}));
                }
            }
            "welcome" => {
                self.source_intro = x["show"] == true;
                self.local.welcomed = !self.source_intro;
            }
            "firmware-dialog" => {
                if x["show"] == true && distribution::root().is_none() {
                    self.dialog = "image".into();
                } else {
                    self.dialog.clear();
                }
            }
            "bypass" => {
                let index = self
                    .project
                    .parts
                    .iter()
                    .position(|p| p.id == "bypass")
                    .unwrap();
                self.control(index, x["value"].clone(), false);
            }
            "render" => self.execute("render"),
            "spectrum" => {
                self.audio.hide = true;
                self.audio.focus = 2;
                self.audio.overlay = true;
            }
            "profile" => self.execute("profile"),
            "change" => {
                self.analysis.drawer = 0;
                self.analysis.message.clear();
            }
            "maximize" => {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(x["on"] == true));
            }
            "shot" => {
                next = false;
                if l.stage == 0 && dt > 0.24 {
                    ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
                    l.stage = 1
                } else if l.stage == 1 {
                    let img = ctx.input(|i| {
                        i.events.iter().find_map(|e| {
                            if let Event::Screenshot { image, .. } = e {
                                Some(image.clone())
                            } else {
                                None
                            }
                        })
                    });
                    if let Some(im) = img {
                        let mut pixels = Vec::with_capacity(im.pixels.len() * 3);
                        for c in &im.pixels {
                            pixels.extend(&c.to_array()[..3]);
                        }
                        image::save_buffer_with_format(
                            l.root.join(format!("{}.webp", txt(&x["name"]))),
                            &pixels,
                            im.size[0] as u32,
                            im.size[1] as u32,
                            image::ColorType::Rgb8,
                            image::ImageFormat::WebP,
                        )
                        .unwrap();
                        next = true;
                    }
                }
            }
            _ => {}
        }
        let a = &self.analysis;
        if next || dt > num(&x["s"]) + (if op == "shot" { 8. } else { 310. }) {
            let mut info = json!({"cmd":x,"ms":l.start.elapsed().as_millis(),"elapsed":dt,"loaded":a.current.is_some(),"active":a.flight.is_some(),"message":a.message,"fault":self.fault,"live":self.live,"controls":self.status["controls"],"output_frames":self.status["output_frames"],"prefill_s":self.status["file_prefill_s"],"startup_wait_s":self.status["startup_wait_s"],"rendered":self.status["rendered_frames"],"health":self.status["health"],"overruns":self.status["input_overruns"],"underruns":self.status["output_underruns"],"storage_limited":a.storage.is_some(),"prefix_replay_available":a.storage.as_ref().is_some_and(|s|s.prefix.is_some()),"evidence":a.current.as_ref().map(|r| &r.data["timing_evidence"]),"analysis_ms":a.last_ms,"frames":l.frames.len(),"view":[ctx.content_rect().width(),ctx.content_rect().height()]});
            info["canvas"] = json!({"pan":[self.bench.pan.x,self.bench.pan.y],"edit":self.bench.edit,"panel":self.project.panel(),"focus":ctx.input(|i|i.focused),"cursor":format!("{:?}",ctx.output(|o| o.cursor_icon))});
            info["paused"] = json!(self.paused);
            info["position"] = json!(self.monitor.offset);
            info["version"] = json!(env!("CARGO_PKG_VERSION"));
            for k in [
                "preview_policy",
                "preview_control_ms",
                "preview_presented_frames",
                "preview_adjustments",
                "preview_missed_frames",
                "preview_headroom_ms",
                "preview_lead_ms",
                "progress_age_ms",
                "preview_peak_late_ms",
                "worker_phase",
                "worker_peak_recent_ns",
                "preview_late_callbacks",
                "preview_recovery_frames",
            ] {
                info[k] = self.status[k].clone();
            }
            if l.soak.is_some() {
                for key in [
                    "file_pacing_slip_s",
                    "preview_recoveries",
                    "preview_missed_frames",
                    "preview_late_callbacks",
                    "preview_rate_x",
                    "preview_peak_late_ms",
                    "preview_resyncs",
                    "preview_lead_ms",
                    "preview_headroom_ms",
                    "progress_age_ms",
                    "direct_audio",
                    "preview_prefill_s",
                    "speed",
                ] {
                    info[key] = self.status[key].clone();
                }
                info["dial"] = self
                    .project
                    .parts
                    .iter()
                    .find(|p| p.kind == "encoder")
                    .map(|p| p.value.clone())
                    .unwrap_or(Value::Null);
            }
            info["ui"] = json!({"tab":self.tab,"page":a.ws.page,"selection":a.ws.selected,"focus":a.ws.focus,"timeout":!next,"cycle":l.soak.as_ref().map(|s|s.cycle),"firmware":self.project.hash,"matched":a.current.as_ref().map(|r|workspace::current(&r.data,&self.project.hash,&self.project.board,&self.project.panel(),&self.clip)),"rendered_audio":!self.stats.is_null(),"minimized":ctx.input(|i|i.viewport().minimized),"scale":ctx.pixels_per_point()});
            if let Some(r) = &a.current {
                let m = &r.data["m30"];
                info["m30"] = json!({"observed":m["observed_callbacks"],"sampled":m["sampled_callbacks"],"available":m["available"],"deadline":m["deadline_classification"],"states":items(&m["execution_states"]).len(),"evidence":m["evidence_limitations"]});
            }
            l.log.push(info);
            if let Some(s) = &mut l.soak {
                s.save(l.step, self, false);
            }
            if l.soak.is_some() || std::env::var_os("DAISY_SOAK_LOG").is_some() {
                use std::io::Write;
                if let Ok(mut f) = fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(l.root.join("events.jsonl"))
                {
                    let _ = writeln!(f, "{}", l.log.last().unwrap());
                }
                l.log.clear();
            } else {
                let _ = fs::write(l.root.join("log.json"), serde_json::to_vec(&l.log).unwrap());
            }
            l.then = Instant::now();
            l.step += 1;
            l.stage = 0;
        }
        // A passive wait should not force the GPU to redraw at interactive rates.
        // Keep the existing sampling for active stimuli and explicit stress tests.
        let delay = match op {
            "idle" if !next => ((num(&x["s"]) - dt) * 1000.).max(1.) as u64,
            "stress" if x["continuous"] == true => 0,
            "stress" => 58,
            "until" if !next => 333,
            "wait" | "phase" if a.flight.is_some() && !next => 333,
            "wait" | "delay" if l.soak.is_some() && !next => 100,
            _ => 21,
        };
        ctx.request_repaint_after(Duration::from_millis(delay));
        self.analysis.lab = Some(l);
    }
}
