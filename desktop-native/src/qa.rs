//! Explicit, opt-in QA modes. No OS audio devices. No screenshot readback in trials.
use super::*;
pub struct Test {
    pub mode: String,
    pub fw: String,

    t: Instant,
    pub step: usize,
    last: Instant,
    start: Instant,
    data: Value,
    log: Vec<Value>,
    time: f64,
    shots: usize,
    seq: usize,
}
impl Test {
    pub fn new(args: &[String], t: Instant, gpu: String) -> Self {
        let mode = args
            .get(1)
            .filter(|s| {
                matches!(
                    s.as_str(),
                    "--exercise"
                        | "--perf-qa"
                        | "--m30-soak"
                        | "--soak"
                        | "--gallery"
                        | "--project-review"
                        | "--motion"
                        | "--trial"
                        | "--empty"
                        | "--minimized"
                )
            })
            .cloned()
            .unwrap_or_default();
        let fw = if mode == "--project-review" || (mode == "--soak" && args.len() > 2) {
            args.get(2).cloned().unwrap_or_default()
        } else if mode == "--trial" {
            args.get(2)
                .filter(|s| {
                    matches!(
                        s.as_str(),
                        "controls" | "passthrough" | "biquad" | "reverb" | "delay" | "dsp"
                    )
                })
                .cloned()
                .unwrap_or_else(|| "passthrough".into())
        } else {
            "controls".into()
        };
        Self {
            mode,
            fw,

            t,
            step: 0,
            last: t,
            start: t,
            data: json!({"gpu":gpu}),
            log: vec![],
            time: 0.,
            shots: 0,
            seq: 0,
        }
    }
    pub fn gpu(&self) -> &Value {
        &self.data["gpu"]
    }
    pub fn ready(&mut self, t: Duration) {
        if !self.mode.is_empty() && self.data["startupMs"].is_null() {
            self.data["startupMs"] = json!(t.as_secs_f64() * 1000.)
        }
    }
    pub fn save(&self) {
        let name = if self.mode == "--trial" {
            format!("trial-native-{}", self.fw)
        } else {
            format!("native-{}", &self.mode[2..])
        };
        let _ = std::fs::write(format!("out/{name}.json"), self.data.to_string());
    }
}
impl Studio {
    pub fn test_tick(&mut self, ctx: &Context, t: Instant) {
        if matches!(self.qa.mode.as_str(), "--perf-qa" | "--m30-soak") {
            self.perf_test(ctx, t);
            return;
        }
        if self.qa.mode.is_empty() {
            return;
        }
        if self.qa.data["assetStep"] != self.qa.step || self.qa.data["assets"].is_null() {
            self.qa.data["assetStep"] = json!(self.qa.step);
            self.qa.data["assets"] = self.tex.metrics();
        }
        let age = self.qa.t.elapsed().as_secs_f64();
        let elapsed = self.qa.start.elapsed().as_secs_f64();
        if self.qa.data["firstMs"].is_null() {
            self.qa.data["firstMs"] = json!(age * 1000.);
            self.qa.data["scale"] = json!(ctx.pixels_per_point());
            let r = ctx.content_rect();
            self.qa.data["view"] = json!([r.width(), r.height()]);
            self.qa.save();
        }
        if !self.fault.is_empty() {
            self.qa.data["fault"] = json!(self.fault);
            self.qa.save();
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if self.qa.mode == "--project-review" {
            self.review_project(ctx);
            return;
        }
        if self.qa.mode == "--empty" {
            if self.busy.is_empty() && !self.meta.is_null() {
                self.qa.data["assets"] = self.tex.metrics();
                self.qa.ready(self.opened_at.elapsed());
                self.qa.save();
                if age >= 8. {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                } else {
                    ctx.request_repaint_after(Duration::from_secs_f64(8. - age));
                }
            }
            return;
        }
        let mini = ctx.input(|s| s.viewport().minimized == Some(true));
        if self.qa.mode == "--trial" && mini {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        }
        if self.qa.mode == "--gallery" {
            self.gallery(ctx);
            return;
        }
        if self.qa.mode == "--exercise" {
            self.exercise(ctx);
            return;
        }
        if self.qa.mode == "--motion" {
            self.motion(ctx);
            return;
        }
        let soak = self.qa.mode == "--soak";
        let secs = if soak {
            600.
        } else {
            if self.qa.fw == "reverb" {
                25.
            } else {
                15.
            }
        };
        if self.qa.log.len() < 30000 {
            self.qa.log.push(json!([
                age,
                t.elapsed().as_secs_f64() * 1000.,
                self.tab,
                mini
            ]));
        }
        if self.qa.step == 0 && self.ready && (!soak || age > 10.) {
            self.qa.step = 1;
            self.execute("start");
        } else if self.qa.step == 1 && self.live {
            self.qa.data["bootMs"] = json!(self.boot);
            if self.qa.mode == "--minimized" {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            }
            self.qa.start = Instant::now();
            self.qa.step = 2;
            self.qa.save();
        } else if self.qa.step == 2
            && self.live
            && self.status["rendered_frames"].as_u64().is_some()
            && self.status["virtual_ns"].as_u64().unwrap_or(0) != self.qa.time as u64
        {
            self.qa.time = self.status["virtual_ns"].as_f64().unwrap_or(0.);
            let mut status = self.status.clone();
            status.as_object_mut().unwrap().remove("pid");
            if self.qa.data["samples"]
                .as_array()
                .is_some_and(|s| s.len() >= 4096)
            {
                self.warn("Diagnostic sample limit");
                return;
            }
            if self.qa.data["samples"].is_null() {
                self.qa.data["samples"] = json!([])
            }
            self.qa.data["samples"]
                .as_array_mut()
                .unwrap()
                .push(json!([elapsed, status]));
            if !soak && self.qa.fw == "reverb" && elapsed > 18.5 {
                self.tab = 1
            }
            if self.qa.last.elapsed().as_secs() > 15 {
                self.qa.save();
                self.qa.last = Instant::now();
            }
            if elapsed >= secs + 3.5 {
                self.qa.step = 3;
                self.job(json!({"op":"stop"}));
            }
        } else if self.qa.step == 3 && !self.live {
            self.qa.data["assets"] = self.tex.metrics();
            self.qa.data["draws"] = json!(self.qa.log);
            self.qa.data["stopped"] = json!(true);
            self.qa.save();
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if !self.live {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    // Load a regular sibling-asset project through the production bridge.
    // Only the harness requests a frame readback. Never start device I/O.
    fn review_project(&mut self, ctx: &Context) {
        ctx.request_repaint_after(Duration::from_millis(50));
        if self.qa.t.elapsed().as_secs() > 150 {
            self.warn("Project capture timed out");
            return;
        }
        if !self.busy.is_empty() {
            return;
        }
        match self.qa.step {
            0 if self.ready => {
                self.qa.data["hash"] = json!(self.project.hash);
                self.execute("start");
                self.qa.step = 1;
            }
            1 if self.live && self.status["health"]["instructions"].as_u64().unwrap_or(0) > 0 => {
                let audio = self.status["rendered_frames"].as_u64().unwrap_or(0);
                if audio < 8000
                    && (std::env::var_os("DAISY_REVIEW_AUDIO").is_some()
                        || self.status["peripheral_only"] != true
                        || self.status["health"]["virtual_ns"].as_u64().unwrap_or(0) < 1500000000)
                {
                    return;
                }
                self.qa.data["before"] = self.status.clone();
                if let Some(id) = std::env::args().nth(3) {
                    if let Some(i) = self.project.parts.iter().position(|p| p.id == id) {
                        let kind = &self.project.parts[i].kind;
                        let val = if kind == "encoder" {
                            json!(1)
                        } else if analog(kind) {
                            json!(0.85)
                        } else {
                            json!(true)
                        };
                        self.control(i, val, false);
                        self.qa.data["control"] = json!(id);
                    } else {
                        self.warn("Unknown capture control");
                        return;
                    }
                }
                self.tab = if self.project.parts.is_empty() { 1 } else { 0 };
                self.qa.last = Instant::now();
                self.qa.step = 2;
            }
            2 if self.qa.last.elapsed().as_millis() > 220
                && self.qa.data["control"].is_string()
                && self.qa.data["released"].is_null() =>
            {
                if let Some(i) = self
                    .project
                    .parts
                    .iter()
                    .position(|p| p.kind == "button" && self.qa.data["control"] == p.id)
                {
                    self.control(i, json!(false), false);
                }
                self.qa.data["released"] = json!(true);
            }
            2 if self.qa.last.elapsed().as_millis() > 600
                && self.status["health"]["instructions"].as_u64()
                    > self.qa.data["before"]["health"]["instructions"].as_u64() =>
            {
                self.qa.data["after"] = self.status.clone();
                self.qa.step = 3;
                self.qa.last = Instant::now();
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            }
            3 => {
                let frame = ctx.input(|i| {
                    i.events.iter().find_map(|e| match e {
                        Event::Screenshot { image, .. } => Some(image.clone()),
                        _ => None,
                    })
                });
                if let Some(img) = frame {
                    let pixels: Vec<u8> = img
                        .pixels
                        .iter()
                        .flat_map(|c| c.to_array().into_iter().take(3))
                        .collect();
                    if let Err(e) = image::save_buffer_with_format(
                        "out/native-project-review.webp",
                        &pixels,
                        img.size[0] as u32,
                        img.size[1] as u32,
                        image::ColorType::Rgb8,
                        image::ImageFormat::WebP,
                    ) {
                        self.warn(e);
                        return;
                    }
                    self.qa.data["capture"] = json!(img.size);
                    self.qa.step = 4;
                    self.job(json!({"op":"stop"}));
                } else if self.qa.last.elapsed().as_secs() > 3 {
                    self.qa.step = 2;
                }
            }
            4 if !self.live => {
                self.qa.data["stopped"] = json!(true);
                self.qa.save();
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            _ => {}
        }
    }

    fn gallery(&mut self, ctx: &Context) {
        const SHOTS: [&str; 16] = [
            "workbench",
            "detail",
            "potentiometer",
            "encoder",
            "circuit",
            "library",
            "inspector",
            "radial",
            "wiring",
            "dfm",
            "audio",
            "spectrum",
            "performance",
            "memory",
            "debug",
            "ambience",
        ];
        let detail = std::env::var_os("DAISY_ZOOM_SERIES").is_some();
        let views = ["z050", "z100", "z150", "z200", "z300", "dfm", "variants"];
        if self.qa.seq
            >= if detail {
                views.len() * 2
            } else {
                SHOTS.len() * 5
            }
        {
            self.qa.save();
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        let name = if detail {
            views[self.qa.seq / 2]
        } else {
            SHOTS[self.qa.seq / 5]
        };
        let (w, h, dpi, label): (f32, f32, f32, &str) = if detail {
            (
                1920.,
                1080.,
                if self.qa.seq % 2 == 0 { 1. } else { 2. },
                if self.qa.seq % 2 == 0 { "hd" } else { "4k" },
            )
        } else {
            [
                (1920., 1080., 1., "1920"),
                (1366., 768., 1., "1366"),
                (1536., 864., 1., "1536"),
                (2560., 1440., 1., "2560"),
                (1920., 1080., 1.5, "hidpi"),
            ][self.qa.seq % 5]
        };
        ctx.request_repaint();
        if !self.busy.is_empty() || !self.ready {
            return;
        }
        match self.qa.step {
            0 => {
                if name == "circuit" && !self.live {
                    self.execute("start");
                    return;
                }
                if name == "circuit" && self.status["speed"].is_null() {
                    return;
                }
                if name != "circuit" && self.live {
                    self.job(json!({"op":"stop"}));
                    return;
                }
                self.bench.library = matches!(name, "library" | "circuit");
                self.bench.edit = matches!(name, "inspector" | "radial" | "wiring");
                self.bench.selected = if matches!(name, "inspector" | "radial") {
                    vec![0]
                } else {
                    vec![]
                };
                self.fit();
                if matches!(name, "detail" | "potentiometer" | "encoder") {
                    let (focus, scale) = match name {
                        "detail" => (Pos2::ZERO, 1.63),
                        "encoder" => (self.project.parts[4].position(), 3.0),
                        _ => (self.project.parts[0].position(), 3.),
                    };
                    self.bench.zoom = scale;
                    self.bench.pan =
                        -focus.to_vec2() * scale * ((w - 56.) / 980.0_f32).min((h - 74.) / 568.);
                }
                if detail {
                    self.bench.zoom = match name {
                        "z050" => 0.5,
                        "z150" => 1.5,
                        "z200" => 2.,
                        "z300" => 3.,
                        _ => 1.,
                    };
                    if name == "variants" {
                        for (i, v) in [(5, "Footswitch"), (3, "Amber"), (1, "Slider")] {
                            self.project.parts[i]
                                .more
                                .insert("appearance".into(), json!(v));
                        }
                        self.project.parts[2].value = json!(true);
                        self.project.parts[4].rotation = 90.;
                    }
                }
                self.bench.pending = None;
                self.bench.menu = None;
                self.bench.hot = None;
                if (name == "dfm") != (self.project.board == "seed2-dfm") {
                    self.select_board(name != "dfm")
                }
                if name == "ambience" && self.project.firmware != "example:ambience" {
                    self.example("ambience");
                    return;
                }
                self.tab = match name {
                    "audio" | "spectrum" | "ambience" => 1,
                    "performance" => 2,
                    "memory" => 3,
                    "debug" => 4,
                    _ => 0,
                };
                if self.tab == 1 && self.stats.is_null() {
                    self.execute("render");
                    return;
                }
                if self.tab == 2 && self.profile.is_null() {
                    self.execute("profile");
                    return;
                }
                self.audio.hide = name == "spectrum";
                self.audio.source = false;
                self.audio.focus = if name == "spectrum" { 2 } else { 0 };
                self.audio.gain = true;
                self.audio.overlay = name == "spectrum";
                ctx.set_pixels_per_point(dpi);
                self.qa.step = 1;
                self.qa.last = Instant::now();
            }
            1 => {
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(w, h)));
                self.qa.step = 2;
                self.qa.last = Instant::now();
            }
            2 => {
                if name == "radial" {
                    self.bench.menu = Some((
                        pos2(w * 0.37, h * 0.43),
                        Instant::now() - Duration::from_secs(1),
                        false,
                    ));
                    self.bench.hot = Some(1)
                }
                if name == "wiring" {
                    self.bench.pending = Some((0, 0))
                }
                if self.qa.last.elapsed().as_millis() > 165 {
                    self.qa.step = 3
                }
            }
            3 => {
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
                self.qa.step = 4;
                self.qa.last = Instant::now();
            }
            _ => {
                let shot = ctx.input(|i| {
                    i.events.iter().find_map(|e| {
                        if let Event::Screenshot { image, .. } = e {
                            Some(image.clone())
                        } else {
                            None
                        }
                    })
                });
                if let Some(img) = shot {
                    let path = "out/m185/after";
                    std::fs::create_dir_all(path).unwrap();
                    let mut pixels = Vec::with_capacity(img.pixels.len() * 3);
                    for c in &img.pixels {
                        pixels.extend_from_slice(&c.to_array()[..3])
                    }
                    let key = format!("{name}-{label}");
                    image::save_buffer_with_format(
                        format!("{path}/{key}.webp"),
                        &pixels,
                        img.size[0] as u32,
                        img.size[1] as u32,
                        image::ColorType::Rgb8,
                        image::ImageFormat::WebP,
                    )
                    .unwrap();
                    self.qa.data["captures"][key] = json!(img.size);
                    self.qa.save();
                    self.qa.seq += 1;
                    self.qa.step = 0;
                } else if self.qa.last.elapsed().as_secs() > 4 {
                    self.qa.step = 3
                }
            }
        }
    }
    // Opt-in presentation trial. Only the LED segment runs the ARM example.
    fn exercise(&mut self, ctx: &Context) {
        if !self.ready || !self.busy.is_empty() {
            return;
        }
        ctx.request_repaint();
        let n = self.qa.step;
        if n == 0 {
            self.qa.step = 1;
            self.qa.start = Instant::now();
            return;
        }
        let d = self.qa.start.elapsed().as_secs_f64();
        let age = self.qa.t.elapsed().as_secs_f64();
        if self.qa.log.len() < 30000 {
            self.qa.log.push(json!([
                age,
                n,
                d,
                self.status["controls"]["signal"]["value"]
            ]));
        }
        match n {
            1 => self.bench.zoom = 1.1 + 0.62 * (d * 3.).sin() as f32,
            2 => {
                self.bench.zoom = 1.;
                self.bench.pan = vec2(118. * (d * 5.).sin() as f32, 0.);
            }
            3 => {
                self.fit();
                let tick = (d * 16.) as usize;
                if self.qa.shots != tick {
                    self.control(4, json!(1), false);
                    self.qa.shots = tick;
                }
            }
            4 | 7 => {
                let on = (d * if n == 4 { 10. } else { 2. }) as usize % 2 == 1;
                if self.project.parts[5].value != on {
                    self.control(5, json!(on), false);
                }
            }
            5 => {
                if self.project.board != "seed2-dfm" {
                    self.select_board(false);
                }
            }
            6 => {
                if self.project.board != "seed3" {
                    self.select_board(true);
                }
                if !self.live {
                    self.control(5, json!(false), false);
                    self.execute("start");
                    return;
                }
            }
            8 => {
                if self.live {
                    self.job(json!({"op":"stop"}));
                    return;
                }
                if self.project.parts.len() < 48 {
                    self.project.parts.clear();
                    for j in 0..48 {
                        let x = if j % 8 < 4 { -1. } else { 1. } * (340. + 125. * (j % 4) as f32);
                        self.project.parts.push(Part::new(
                            "pot",
                            &format!("knob{j}"),
                            "Gain",
                            x,
                            (j / 8) as f32 * 178. - 445.,
                            &[],
                            0,
                        ));
                    }
                    self.qa.start = Instant::now();
                    return;
                }
                self.bench.pan.x = 24. * (d * 4.).sin() as f32;
            }
            _ => {
                self.qa.data["events"] = json!(self.qa.log);
                self.qa.save();
                ctx.send_viewport_cmd(ViewportCommand::Close);
                return;
            }
        }
        if n == 6 || d > if n == 7 { 8. } else { 5. } {
            self.qa.data["byStep"][n.to_string()] = self.tex.metrics();
            self.qa.step += 1;
            self.qa.start = Instant::now();
        }
    }
    fn motion(&mut self, ctx: &Context) {
        let d = self.qa.start.elapsed().as_secs_f64();
        if !self.ready || !self.busy.is_empty() {
            return;
        }
        if self.qa.step == 0 {
            self.qa.start = Instant::now();
            self.qa.step = 1;
            ctx.request_repaint();
            return;
        }
        let n = self.qa.step;
        let elapsed = self.qa.t.elapsed().as_secs_f64();
        if self.qa.log.len() < 25000 {
            self.qa.log.push(json!([elapsed, n, d, self.qa.shots]));
        }
        match n {
            1 => {
                ctx.request_repaint_after(Duration::from_secs(1));
            }
            2 => {
                self.bench.pan = vec2((d * 5.).sin() as f32 * 95., 0.);
                self.bench.zoom = 1. + (d * 4.).cos() as f32 * 0.18;
            }
            3 => {
                self.fit();
                self.control(0, json!(0.5 + 0.4 * (d * 5.).sin()), false);
            }
            4 => {
                self.bench.menu = if d.fract() < 0.75 {
                    Some((
                        pos2(490., 350.),
                        Instant::now() - Duration::from_secs_f64(d.fract()),
                        false,
                    ))
                } else {
                    None
                };
                self.bench.hot = Some((d * 12.) as usize % 8);
            }
            5 => {
                self.bench.menu = None;
                self.tab = (d * 3.) as usize % 5;
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            6 => {
                if self.qa.shots < 10 {
                    self.qa.shots += 1;
                    self.example(if self.qa.shots % 2 == 0 {
                        "controls"
                    } else {
                        "passthrough"
                    });
                    return;
                }
            }
            _ => {
                self.qa.data["assets"] = self.tex.metrics();
                self.qa.data["events"] = json!(self.qa.log);
                self.qa.save();
                ctx.send_viewport_cmd(ViewportCommand::Close);
                return;
            }
        }
        if d > 5. || n == 6 {
            self.qa.step += 1;
            self.qa.start = Instant::now();
            ctx.request_repaint();
        }
        if (2..=4).contains(&n) {
            ctx.request_repaint()
        }
    }
}
