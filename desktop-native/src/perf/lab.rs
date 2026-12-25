//! Opt-in native test driver. Only reads commands when launched with --perf-qa.
//! Uses the same workspace, process supervisor, and renderer as interactive sessions.
use super::*;
use std::fs;
pub(super) struct Lab {
    root: PathBuf,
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
    pub(crate) fn perf_test(&mut self, ctx: &Context, t: Instant) {
        let now = Instant::now();
        let mut l = self.analysis.lab.take().unwrap_or_else(|| {
            let root = PathBuf::from(std::env::var_os("DAISY_ANALYSIS_QA").expect("QA directory"));
            let commands =
                serde_json::from_slice(&fs::read(root.join("commands.json")).unwrap()).unwrap();
            Lab {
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
        let dt = l.then.elapsed().as_secs_f32();
        let a = &mut self.analysis;
        if l.frames.len() < 150000 && std::env::var_os("DAISY_SOAK_LOG").is_none() {
            l.frames.push(t.elapsed().as_micros() as u64);
        }
        let Some(x) = l.commands.get(l.step) else {
            let _ = fs::write(
                l.root.join("frames.json"),
                json!({"ui_us":l.frames,"elapsed":l.start.elapsed().as_secs_f64()}).to_string(),
            );
            ctx.send_viewport_cmd(ViewportCommand::Close);
            self.analysis.lab = Some(l);
            return;
        };
        let op = x["op"].as_str().unwrap_or_default();
        let mut next = true;
        match op {
            "ready" => next = self.ready,
            "fw" => self.example(x["name"].as_str().unwrap()),
            "load" => self.load(
                Project {
                    parts: vec![],
                    ..Project::default()
                },
                txt(&x["path"]),
                "demo".into(),
            ),
            "live" => self.execute(if self.live { "stop" } else { "start" }),
            "control" => self.control(
                0,
                json!(x["value"].as_f64().unwrap_or(0.64).clamp(0., 1.)),
                false,
            ),
            "wait" => next = dt > num(&x["s"]) && a.flight.is_none() && self.busy.is_empty(),
            "capture" => {
                a.preset = (n(&x["preset"]) as usize).min(2);
                self.tab = 2;
                self.request_analysis(ctx)
            }
            "cancel" => a.cancel(),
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
            "export" => {
                if let Some(r) = &a.current {
                    a.start(Work::Write(l.root.join("export.json"), r.data.clone()), ctx)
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
                if i > 0.065 {
                    l.last = Instant::now();
                    let j = (dt * 12.) as usize;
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
                a.ix = n(&x["ix"]) as usize;
                a.selected = n(&x["selected"]) as usize;
                a.drawer = n(&x["drawer"]) as usize;
                a.preset = n(&x["preset"]) as usize;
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
            "delay" => next = dt > num(&x["s"]),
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
        if next || dt > num(&x["s"]) + 310. {
            let info = json!({"cmd":x,"ms":l.start.elapsed().as_millis(),"elapsed":dt,"loaded":a.current.is_some(),"active":a.flight.is_some(),"message":a.message,"fault":self.fault,"live":self.live,"controls":self.status["controls"],"output_frames":self.status["output_frames"],"prefill_s":self.status["file_prefill_s"],"startup_wait_s":self.status["startup_wait_s"],"rendered":self.status["rendered_frames"],"health":self.status["health"],"overruns":self.status["input_overruns"],"underruns":self.status["output_underruns"],"storage_limited":a.storage.is_some(),"prefix_replay_available":a.storage.as_ref().is_some_and(|s|s.prefix.is_some()),"evidence":a.current.as_ref().map(|r| &r.data["timing_evidence"]),"analysis_ms":a.last_ms,"frames":l.frames.len(),"view":[ctx.content_rect().width(),ctx.content_rect().height()]});
            l.log.push(info);
            if std::env::var_os("DAISY_SOAK_LOG").is_some() {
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
        ctx.request_repaint_after(Duration::from_millis(if op == "stress" { 58 } else { 21 }));
        self.analysis.lab = Some(l);
    }
}
