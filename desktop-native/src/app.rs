use super::*;
fn remember(q: &mut VecDeque<String>, s: String) {
    if q.len() == 160 {
        q.pop_front();
    }
    q.push_back(s);
}
impl Studio {
    pub fn warn(&mut self, s: impl ToString) {
        self.retry_job = None;
        self.fault = s.to_string();
        remember(&mut self.messages, self.fault.clone());
        self.drawer = 2
    }
    pub fn job(&mut self, v: Value) {
        if !self.busy.is_empty() {
            return;
        }
        if v["op"] == "open" || v["op"] == "save" {
            self.local.pending = txt(&v["path"]);
        }
        if self.bridge.send(v.clone()) {
            if matches!(v["op"].as_str(), Some("start" | "render" | "stop")) {
                distribution::mark(&format!("{}-requested", txt(&v["op"])));
            }
            self.busy = txt(&v["op"]);
            self.fault.clear()
        } else {
            self.warn("Controller unavailable · reopen the application")
        }
    }
    pub fn load(&mut self, p: Project, fw: String, clip: String) {
        let pins = board_pins(p.board == "seed3", &self.meta);
        if !p.valid(&pins) {
            self.warn("Incompatible project or pin assignment");
            return;
        }
        self.artifact = fw;
        self.clip = clip;
        self.project = p;
        self.pins = pins;
        self.bench = Bench {
            zoom: 1.,
            library: self.project.prefs["library"] == true,
            ..Default::default()
        };
        self.ready = false;
        self.audio = Audio::default();
        self.monitor.offset = 0;
        self.stats = Value::Null;
        self.mem = Value::Null;
        self.profile = Value::Null;
        self.status = Value::Null;
        self.tab = 0;
        self.drawer = 0;
        self.undo.clear();
        self.redo.clear();
        self.replay = false;
        self.events.clear();
        self.record = false;
        if !self.artifact.is_empty() {
            self.job(json!({"op":"image","firmware":self.artifact}))
        }
    }
    pub fn example(&mut self, fw: &str) {
        let mut p = Project::default();
        let f = format!("example:{fw}");
        p.firmware = f.clone();
        if matches!(fw, "ambience" | "echo" | "filter") {
            p.name = "Room ambience".into();
            p.tail = 48000;
            p.parts[0].label = "Mix".into();
            p.parts[1].kind = "pot".into();
            p.parts[1].label = "Decay".into();
            p.parts[1].value = json!(0.72);
            p.parts[1].initial = json!(0.72);
            p.parts.truncate(2);
            p.parts[1].x = 420.;
            p.parts[1].y = 0.;
            if fw != "ambience" {
                let (name, a, b, tail) = if fw == "filter" {
                    ("Stereo filter", "Cutoff", "Output", 96)
                } else {
                    ("SDRAM delay", "Time", "Feedback", 48000)
                };
                p.name = name.into();
                p.parts[0].label = a.into();
                p.parts[1].label = b.into();
                p.tail = tail;
            }
        } else if fw == "diagnostic" {
            p.name = "Hardware diagnostic".into();
            p.parts
                .retain(|part| matches!(part.label.as_str(), "Gain" | "Expression" | "Signal"));
        } else if fw != "controls" {
            p.name = fw.to_string();
            if self.qa.mode == "--trial" {
                p.board = "seed2-dfm".into()
            } else {
                p.parts.clear();
            }
        }
        if fw == "reverb" {
            p.tail = 48000
        }
        if fw == "delay" {
            p.tail = 352
        }
        self.load(p, f, "demo".into())
    }
    pub fn execute(&mut self, op: &str) {
        if !self.ready || !self.busy.is_empty() {
            return;
        }
        let p = &self.project;
        let mut req = json!({"op":op,"firmware":self.artifact,"hash":p.hash,"panel":p.panel(),"board":p.board,"frames":p.frames,"blocks":p.blocks,"binary":true,"tail":p.tail,"record":self.record});
        if op == "render" && self.replay {
            req["replay"] = json!(self.path)
        }
        if op == "start" {
            if !self.prepare_audio(&mut req) {
                return;
            }
            if let Some(dir) = distribution::data() {
                let _ = std::fs::remove_file(dir.join(format!("cancel-{}", std::process::id())));
            }
            self.status = Value::Null;
            self.stats = Value::Null;
            self.audio.scope.clear();
            self.audio.play = false;
        }
        self.job(req)
    }
    pub fn invalidate(&mut self) {
        self.stats = Value::Null;
        self.status = Value::Null;
        self.audio.out = Default::default();
        self.audio.peaks = [0.; 4];
        self.audio.play = false;
        self.replay = false;
    }
    pub fn begin(&mut self) {
        self.undo.push_back(self.project.clone());
        if self.undo.len() > 48 {
            self.undo.pop_front();
        }
        self.redo.clear();
    }
    fn restore(&mut self, p: Project) {
        self.bench.selected.clear();
        self.bench.pending = None;
        self.bench.wire = None;
        self.bench.pin = None;
        self.bench.anchor = None;
        self.bench.highlight = None;
        self.bench.pinned = None;
        self.bench.moving_point = None;
        self.bench.entry = None;
        self.pins = board_pins(p.board == "seed3", &self.meta);
        self.project = p;
        self.invalidate();
        self.profile = Value::Null;
    }
    pub fn history(&mut self, redo: bool) {
        if self.live || !self.busy.is_empty() {
            return;
        }
        if redo {
            if let Some(p) = self.redo.pop() {
                self.undo.push_back(self.project.clone());
                self.restore(p)
            }
        } else if let Some(p) = self.undo.pop_back() {
            self.redo.push(self.project.clone());
            self.restore(p)
        }
    }
    pub fn select_board(&mut self, seed: bool) {
        let pins = board_pins(seed, &self.meta);
        if !self.project.valid(&pins) {
            self.warn("Disconnect pins unavailable on the requested board");
            return;
        }
        self.begin();
        self.project.board = if seed { "seed3" } else { "seed2-dfm" }.into();
        self.restore(self.project.clone())
    }
    pub fn control(&mut self, i: usize, value: Value, push: bool) {
        if !self.busy.is_empty() || i >= self.project.parts.len() {
            return;
        }
        let part = &mut self.project.parts[i];
        if output(&part.kind) {
            return;
        }
        let id = format!("{}{}", part.id, if push { ".push" } else { "" });
        if self.live {
            if part.wires.iter().any(|w| w.pin.is_empty()) {
                self.warn("Connect all terminals first");
                return;
            }
            if !self
                .bridge
                .send(json!({"op":"control","events":[{"id":id,"value":value}]}))
            {
                distribution::mark("control-queue-full");
                self.warn("Input queue full · stop and check controls");
                return;
            }
        }
        if self.live {
            distribution::mark("control-dispatched");
        }
        remember(&mut self.events, format!("{id}    →    {value}"));
        if !push {
            part.value = if part.kind == "encoder" {
                json!(part
                    .value
                    .as_i64()
                    .unwrap_or(0)
                    .saturating_add(value.as_i64().unwrap_or(0)))
            } else {
                value
            }
        }
        if !self.live {
            self.invalidate()
        }
    }
    fn receive(&mut self, r: Reply) {
        let op = r.op.as_str();
        if op == self.busy {
            self.busy.clear();
            remember(&mut self.messages, format!("{op}    {:.1} ms", r.ms))
        }
        if op == "status" {
            self.poll = false
        }
        if op == "samples" {
            self.tap = false
        }
        if !r.error.is_empty() {
            distribution::mark(&format!("{}-error", op));
            self.local.pending.clear();
            if op == "fatal" {
                self.local.failed = true;
                self.monitor.stopping = false;
                self.backend_ready = false;
                self.poll = false;
                self.tap = false;
                self.paused = false;
                self.live = false;
                self.ready = false;
                self.busy.clear()
            }
            if op == "start" || op == "fatal" {
                self.monitor.hardware = false;
            }
            if op == "start" || op == "image" {
                self.drawer = 2;
                distribution::mark("startup-error");
            }
            self.warn(r.error);
            self.retry_job = match op {
                "start" => Some("start"),
                "render" => Some("render"),
                _ => None,
            };
            return;
        }
        let v = r.data;
        match op {
            "info" => {
                self.backend_ready = true;
                distribution::mark("backend-ready");
                if !self.meta.is_null() {
                    if self.meta != v {
                        self.local.failed = true;
                        self.warn("Board metadata mismatch. Repair the installation.");
                    }
                    return;
                }
                self.meta = v;
                let fw = self.qa.fw.clone();
                if self.qa.mode == "--project-review"
                    || (self.qa.mode == "--soak" && fw.ends_with(".daisy"))
                {
                    self.job(json!({"op":"open","path":fw}))
                } else if self.qa.mode == "--empty"
                    || (self.qa.mode.is_empty()
                        && distribution::root().is_none()
                        && !std::path::Path::new("benchmarks/build-controls/controls.elf")
                            .is_file())
                {
                    self.load(
                        Project {
                            firmware: String::new(),
                            name: "Untitled".into(),
                            parts: vec![],
                            ..Default::default()
                        },
                        String::new(),
                        "demo".into(),
                    )
                } else {
                    self.example(&fw)
                }
            }
            "open" => match serde_json::from_value::<Project>(v["project"].clone()) {
                Ok(p) => {
                    distribution::mark("project-opened");
                    self.load(p, txt(&v["firmware"]), txt(&v["audioFile"]))
                }
                Err(e) => self.warn(e),
            },
            "image" => {
                if !self.project.hash.is_empty()
                    && self.project.hash != v["hash"]
                    && self.project.hash != v["originalHash"]
                {
                    self.warn("Project ELF fingerprint mismatch");
                    return;
                }
                distribution::mark("image-loaded");
                self.project.hash = txt(&v["hash"]);
                self.mem = v["memory"].clone();
                self.job(json!({"op":"audio","path":self.clip,"binary":true}))
            }
            "save" => {
                self.local.remember();
                distribution::mark("save-complete");
            }
            "export" => distribution::mark("wav-exported"),
            "audio" => {
                self.local.remember();
                self.audio = Audio::default();
                self.monitor.offset = 0;
                self.audio.input = sound::Track::new(r.audio);
                self.ready = !self.artifact.is_empty() && !self.project.hash.is_empty();
                distribution::mark("example-ready");
                self.qa.ready(self.opened_at.elapsed());
            }
            "devices32" => {
                self.monitor.scanned = true;
                self.monitor.devices = items(&v).to_vec();
            }
            "start" | "pause" | "status" | "mute" | "monitor" => {
                if op != "start" && !self.live {
                    return;
                }
                if !self.monitor.live_input {
                    self.audio.cursor = num(&v["cursor"]);
                }
                if v["ended"] == true && self.busy.is_empty() {
                    self.job(json!({"op":"stop"}));
                }
                if let Some(err) = v["monitor"]["monitor_error"]
                    .as_str()
                    .filter(|e| !e.is_empty())
                {
                    self.monitor_stop();
                    self.warn(err);
                }
                if op == "start" {
                    self.live = true;
                    distribution::mark("firmware-running");
                    self.bench.edit = false;
                    self.bench.pending = None;
                    self.boot = r.ms;
                    self.bench.held = None;
                    self.bench.menu = None;
                    self.bench.drag = None;
                    self.bench.moving = false;
                }
                self.paused = v["paused"] == true;
                if !v["fault"].is_null() || !v["command_error"].is_null() {
                    let err = if v["fault"].is_null() {
                        txt(&v["command_error"])
                    } else {
                        txt(&v["fault"])
                    };
                    if !v["fault"].is_null() {
                        self.job(json!({"op":"stop"}))
                    }
                    self.warn(err)
                }
                if self.artifact == "example:controls"
                    && std::env::var_os("DAISY_STARTUP_TRACE").is_some()
                {
                    let bypass = &v["controls"]["bypassLED"]["value"];
                    if bypass != &self.status["controls"]["bypassLED"]["value"] {
                        if let Some(on) = bypass.as_bool() {
                            distribution::mark(if on {
                                "bypass-led-on"
                            } else {
                                "bypass-led-off"
                            });
                        }
                    }
                    let signal = &v["controls"]["signal"]["value"];
                    if signal != &self.status["controls"]["signal"]["value"] {
                        if let Some(on) = signal.as_bool() {
                            distribution::mark(if on { "signal-on" } else { "signal-off" })
                        }
                    }
                }
                self.status = v;
            }
            "stop" => {
                if v["take_frames"].as_u64().unwrap_or(0) > 0 {
                    self.audio.out = sound::Track::new(r.audio);
                    self.tab = 1;
                }
                self.monitor.stopping = false;
                distribution::mark("firmware-stopped");
                self.monitor.hardware = false;
                self.live = false;
                self.paused = false;
                self.audio.scope.clear();
                if self.restart {
                    self.restart = false;
                    self.execute("start")
                }
            }
            "samples" => self.audio.scope = r.audio,
            "render" => {
                distribution::mark("rendered");
                self.audio.out = sound::Track::new(r.audio);
                self.stats = v;
                self.audio.cursor = 0.;
            }
            "profile" => self.profile = v,
            _ => {}
        }
    }
    pub fn state(&self) -> &str {
        if !self.fault.is_empty() {
            "Check diagnostics"
        } else if !self.backend_ready {
            "Backend initializing"
        } else if self.busy == "image" || self.busy == "audio" {
            "Loading firmware and audio"
        } else if !self.busy.is_empty() {
            &self.busy
        } else if self.paused {
            "Paused"
        } else if self.live {
            "Running"
        } else if self.ready {
            "Ready · stopped"
        } else {
            "No image"
        }
    }
    pub fn status_data(&self) -> &Value {
        if self.live || self.stats.is_null() {
            &self.status
        } else {
            &self.stats
        }
    }
    fn run_button(&mut self, ui: &mut Ui) {
        if self.busy == "start" {
            // A spinning widget repaints the entire board on every frame. On
            // software renderers this competes with the emulator's cold load.
            // The bridge requests a repaint on completion or failure.
            if let Some(dir) = distribution::data() {
                if ui
                    .button("Starting... Cancel")
                    .on_hover_text("Cancel while waiting for Renode to connect")
                    .clicked()
                {
                    if std::fs::write(dir.join(format!("cancel-{}", std::process::id())), b"1")
                        .is_err()
                    {
                        self.warn("Could not notify the local worker. Check data folder access.");
                    }
                }
            } else {
                ui.label("Starting…");
            }
            return;
        }
        let (k, s) = if self.live && self.monitor.live_input {
            (
                25,
                if self.status["monitor"]["monitor_muted"] != false {
                    "Unmute"
                } else {
                    "Mute"
                },
            )
        } else if self.live && !self.paused {
            (8, "Pause")
        } else if self.live {
            (6, "Resume")
        } else if self.offline {
            (6, "Render")
        } else {
            (6, "Run")
        };
        ui.add_enabled_ui(self.ready && self.busy.is_empty(), |ui| {
            if tool(
                ui,
                k,
                s,
                if s == "Run" { "Run firmware · F5" } else { s },
                true,
                false,
            )
            .clicked()
            {
                if self.live && self.monitor.live_input {
                    self.toggle_mute()
                } else if self.live {
                    self.job(json!({"op":"pause"}))
                } else {
                    self.execute(if self.offline { "render" } else { "start" })
                }
            }
            if ui
                .add_enabled_ui(self.live, |ui| tool(ui, 7, "", "Stop · F6", false, false))
                .inner
                .clicked()
            {
                self.job(json!({"op":"stop"}))
            }
            if tool(ui, 15, "", "Cold reset and run", false, false).clicked() {
                if self.live {
                    self.restart = !self.monitor.hardware;
                    self.job(json!({"op":"stop"}))
                } else {
                    self.execute("start")
                }
            }
        });
    }
    pub(crate) fn accept_path(&mut self, op: &str) {
        self.dialog.clear();
        match op {
            "image" => {
                let mut p = self.project.clone();
                p.firmware = self.path.rsplit(['/', '\\']).next().unwrap_or("").into();
                p.hash.clear();
                self.load(p, self.path.clone(), self.clip.clone())
            }
            "audio" => {
                self.clip = self.path.clone();
                self.project.audio = self.clip.rsplit(['/', '\\']).next().unwrap_or("").into();
                self.ready = false;
                self.invalidate();
                self.job(json!({"op":"audio","path":self.clip,"binary":true}))
            }
            "save" => {
                self.project.prefs["library"] = json!(self.bench.library);
                let mut assets = json!({});
                if !self.artifact.is_empty() && !self.artifact.starts_with("example:") {
                    assets["firmware"] = json!(self.artifact);
                }
                if self.clip != "demo" && !self.clip.is_empty() {
                    assets["audioFile"] = json!(self.clip);
                }
                self.job(
                    json!({"op":"save","project":self.project,"path":self.path,"assets":assets}),
                )
            }
            "replay" => {
                self.replay = true;
                self.execute("render");
                self.replay = false;
            }
            _ => self.job(json!({"op":op,"path":self.path})),
        }
    }
    fn welcome(&mut self, ctx: &Context) {
        if self.local.failed {
            Modal::new(Id::new("lost")).show(ctx, |ui| {
                ui.heading("Backend disconnected");
                ui.label(&self.fault);
                if ui.button("Reconnect").clicked() {
                    self.bridge = Bridge::new(ctx.clone());
                    self.local.failed = false;
                    self.restart = false;
                    if !self.meta.is_null() {
                        self.bridge.send(json!({"op":"info"}));
                    }
                    if self.meta.is_null() {
                        self.job(json!({"op":"info"}));
                    } else if !self.artifact.is_empty() {
                        self.job(json!({"op":"image","firmware":self.artifact}));
                    }
                }
            });
            return;
        }
        if !self.local.welcomed
            && (self.source_intro || (self.qa.mode.is_empty() && distribution::root().is_some()))
        {
            Modal::new(Id::new("welcome")).show(ctx,|ui|{
                ui.set_width(390.);
                ui.horizontal(|ui|{
                    ui.image((self.tex.brand.id(), vec2(25.,25.)));
                    ui.heading("Welcome to SeedBench");
                    ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                        ui.colored_label(TEAL, concat!("v", env!("CARGO_PKG_VERSION")));
                    });
                });
                ui.label("Run a virtual Seed3 with stereo test input. Your microphone and speakers stay off.");
                ui.add_space(10.);
                if self.meta.is_null() || !self.busy.is_empty(){ui.label("Preparing the workbench…");return;}
                let mut close=false;
                if ui.add_sized([390.,38.],Button::new(RichText::new("Explore Gain & Bypass").strong().color(Color32::from_rgb(12,34,33))).fill(TEAL)).clicked() || (!ctx.wants_keyboard_input() && ctx.input(|i|i.key_pressed(Key::Enter))) {close=true;}
                ui.small("Run (F5). Turn Gain to zero (F7) and back up (F8). Watch Signal switch off and on.");
                ui.add_space(6.);
                ui.horizontal(|ui|{
                    for (label,op) in [("Open firmware","image"),("Open project","open")]{
                        if ui.button(label).clicked(){close=true;self.ask(op);}
                    }
                    if ui.button("New project").clicked(){
                        self.load(Project{name:"Untitled".into(),firmware:String::new(),parts:vec![],..Default::default()},String::new(),"demo".into());
                        self.bench.library=true;self.bench.edit=true;close=true;
                    }
                });
                section(ui,"Examples");
                let welcome_examples = if distribution::root().is_some() {
                    [("Stereo passthrough","passthrough"),("Adjustable filter","filter"),("SDRAM delay","echo")]
                } else { [("Stereo passthrough","passthrough"),("Room ambience · Mix and Decay","ambience"),("SDRAM delay","delay")] };
                for (title,fw) in welcome_examples {
                    if ui.selectable_label(false,title).clicked(){self.example(fw);close=true;}
                }
                if let Some(path)=self.local.recent.first().cloned(){
                    if ui.button("Open recent project").on_hover_text(&path).clicked(){self.job(json!({"op":"open","path":path}));close=true;}
                }
                if close {
                    distribution::mark("welcome-accepted");
                    if !self.ready && self.busy.is_empty() && !self.artifact.is_empty() {
                        self.job(json!({"op":"image","firmware":self.artifact}));
                    }
                    self.local.welcomed=true;self.local.store(); }
            });
        }
    }
    pub fn ask(&mut self, op: &str) {
        #[cfg(windows)]
        if distribution::root().is_some() {
            distribution::mark(&format!("dialog-{op}"));
            if let Some(path) = distribution::choose(op) {
                self.path = path;
                self.accept_path(op);
            }
            return;
        }
        self.dialog = op.into();
        self.path.clear()
    }
    fn finish_input(&mut self, ctx: &Context) {
        if let Some((i, push)) = self.bench.held {
            if (!push && !ctx.input(|s| s.pointer.primary_down()))
                || !ctx.input(|s| s.focused)
                || (push && self.bench.release.is_some_and(|t| Instant::now() >= t))
            {
                self.bench.held = None;
                self.control(i, json!(false), push)
            }
        }
        if let Some(i) = self.bench.entry.filter(|i| *i < self.project.parts.len()) {
            Window::new("Parameter value")
                .anchor(MID, Vec2::ZERO)
                .resizable(false)
                .collapsible(false)
                .show(ctx, |ui| {
                    let mut val = self.project.parts[i].v() * 100.;
                    ui.label(&self.project.parts[i].label);
                    if ui
                        .add(DragValue::new(&mut val).range(0.0..=100.).suffix(" %"))
                        .changed()
                    {
                        self.control(i, json!(val / 100.), false)
                    }
                    if ui.button("Default").clicked() {
                        self.control(i, self.project.parts[i].initial.clone(), false)
                    }
                    if ui.button("Done").clicked() || ctx.input(|s| s.key_pressed(Key::Escape)) {
                        self.bench.entry = None
                    }
                });
        }
    }
    fn shell(&mut self, ctx: &Context) {
        TopBottomPanel::top("top")
            .frame(
                Frame::new()
                    .fill(BAR)
                    .inner_margin(Margin::symmetric(14, 0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.set_height(48.);
                    ui.spacing_mut().item_spacing.x = 4.;
                    ui.image((self.tex.brand.id(), vec2(25.,25.)));
                    ui.label(RichText::new("SeedBench").strong().size(16.));
                    ui.add_space(12.);
                    let title = if ui.max_rect().width() > 1160. {
                        fitted(ui.painter(), &self.project.name, FontId::proportional(14.), 150.)
                    } else {
                        "Project".into()
                    };
                    ui.menu_button(RichText::new(format!("{title}  ▼")).color(DIM), |ui| {
                        ui.add_enabled_ui(!self.live && self.busy.is_empty(), |ui| {
                            if ui.button("New workbench").clicked() {
                                let p = Project {
                                    firmware: String::new(),
                                    name: "Untitled".into(),
                                    parts: vec![],
                                    ..Default::default()
                                };
                                self.load(p, String::new(), "demo".into());
                                self.bench.edit = true;
                                self.bench.library = true;
                                ui.close();
                            }
                            ui.checkbox(&mut self.record, "Record controls on next run");
                            for (name, op) in [
                                ("Open project", "open"),
                                ("Save project", "save"),
                                ("Load ELF", "image"),
                                ("Import WAV", "audio"),
                                ("Export WAV", "export"),
                                ("Export take", "events"),
                                ("Render with event replay", "replay"),
                            ] {
                                if ui.button(name).clicked() {
                                    self.ask(op);
                                    ui.close();
                                }
                            }
                            for path in self.local.recent.clone(){
                                let label=path.rsplit(['/', '\\']).next().unwrap_or("");
                                if ui.button(format!("Recent · {label}")).on_hover_text(&path).clicked(){ self.job(json!({"op":"open","path":path}));ui.close();}
                            }
                            section(ui, "Examples");
                            let source = ["controls",
                                "ambience",
                                "passthrough",
                                "biquad",
                                "delay",
                                "reverb",
                                "dsp",
                            ];
                            let demos=["controls","passthrough","filter","echo","diagnostic"];
                            let names: &[&str]=if distribution::root().is_some(){&demos}else{&source};
                            for &fw in names {
                                if ui
                                    .button(if fw == "ambience" {
                                        "Ambience · Mix + Decay"
                                    } else {
                                        match fw {
                                            "controls"=>"Gain & Bypass",
                                            "filter"=>"Adjustable filter",
                                            "echo"=>"SDRAM delay",
                                            "diagnostic"=>"Hardware diagnostic",
                                            _=>fw
                                        }
                                    })
                                    .clicked()
                                {
                                    self.example(fw);
                                    ui.close()
                                }
                            }
                        });
                    });
                    // Load ELF remains available from Project in the compact toolbar.
                    if ui.max_rect().width() >= 965. {
                        ui.separator();
                        ui.add_space(5.);
                        if ui
                            .add_enabled(!self.live && self.busy.is_empty(), Button::new("Load ELF"))
                            .clicked()
                        {
                            self.ask("image")
                        }
                        let f = if self.artifact.starts_with("example:") {
                            format!("{}.elf", &self.artifact[8..])
                        } else {
                            self.artifact
                                .rsplit(['/', '\\'])
                                .next()
                                .unwrap_or("")
                                .to_owned()
                        };
                        let w = if ui.max_rect().width() > 1160. { 158. } else { 96. };
                        let name = fitted(ui.painter(), &f, FontId::monospace(13.), w);
                        ui.label(RichText::new(name).monospace().color(DIM))
                            .on_hover_text(format!("{}\n{}", self.artifact, self.project.hash));
                    }
                    let gap = if ui.max_rect().width() < 965. {
                        8.
                    } else {
                        (ui.max_rect().center().x - ui.cursor().left() - 90.).max(0.)
                    };
                    ui.add_space(gap);
                    self.run_button(ui);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.menu_button("Settings", |ui| {
                            if ui
                                .checkbox(&mut self.prefs.reduced, "Reduce motion")
                                .changed()
                            {
                                self.local.reduced=self.prefs.reduced;self.local.store();
                                ctx.all_styles_mut(|s| {
                                    s.animation_time = if self.prefs.reduced { 0. } else { 0.1 }
                                });
                            }
                            let mut physical=self.project.view=="Physical";
if ui.checkbox(&mut physical,"Physical contacts").on_hover_text("Show contact roles and pad numbers. Only modeled signals are connectable.").changed(){self.project.view=if physical{"Physical"}else{"Functional"}.into();}

                            ui.add_enabled(!self.live,Checkbox::new(&mut self.record,"Record virtual events"));
                            ui.label("Monitoring is opt-in in Audio setup");
                            ui.separator();
                            if ui.button("Help & third-party notices").clicked() {
                                ui.ctx().data_mut(|d| d.insert_temp(Id::new("guide"), 0usize));
                                ui.close();
                            }
                            ui.weak(concat!("SeedBench ", env!("CARGO_PKG_VERSION")));
                        });
                        if self.live && self.monitor.hardware {
                            let silent=self.status["monitor"]["monitor_muted"]!=false;
                            if ui.add(Button::new(RichText::new(if silent{"Muted"}else{"Mute"}).color(if silent{GOLD}else{RED}))).clicked(){self.toggle_mute();}
                        }else if icon(ui,25,"Audio setup · no physical devices open",false,28.).clicked(){self.tab=1;self.monitor.setup=true;}
                        let state=self.status_data();let bad=["overruns","underruns","tx_errors","rx_errors"].iter().any(|k|num(&state["health"][*k])>0.)||num(&state["input_overruns"])+num(&state["output_underruns"])+num(&state["preview_missed_frames"])>0.;
let (message,color)=if !self.fault.is_empty(){("Fault",RED)}else if bad{("Check I/O",GOLD)}else if state.is_null(){("Standby",DIM)}else{("Healthy",OK)};
ui.label(RichText::new(message).color(color).size(12.)).on_hover_text("Includes startup counters · see Diagnostics");
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(10.), Sense::hover());
                        dot(
                            ui.painter(),
                            r.center(),
                            3.5,
                            color,
                        );
                        ui.separator();
                        ui.add_enabled_ui(!self.live, |ui| {
                            self.mode_select(ui);
                        });
                    });
                });
            });
        let e = ctx.animate_bool_with_time(
            Id::new("console-open"),
            self.drawer != 0,
            if self.prefs.reduced { 0. } else { 0.17 },
        );
        TopBottomPanel::bottom("foot")
            .frame(
                Frame::new()
                    .fill(BAR)
                    .inner_margin(Margin::symmetric(12, 2)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.set_height(22.);
                    ui.spacing_mut().interact_size.y = 22.;
                    ui.spacing_mut().button_padding = vec2(6., 2.);
                    for (i, k) in DRAWERS.iter().enumerate() {
                        if pill(ui, k, self.drawer == i + 1).clicked() {
                            self.drawer = if self.drawer == i + 1 { 0 } else { i + 1 }
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let fault = !self.fault.is_empty();
                        if ui
                            .selectable_label(
                                false,
                                RichText::new(if fault { "1 fault" } else { "0 faults" })
                                    .color(if fault { RED } else { DIM }),
                            )
                            .clicked()
                        {
                            self.drawer = 2;
                        }
                        ui.separator();
                        ui.label(RichText::new(self.state()).size(12.).color(DIM));
                        ui.separator();
                        ui.label(RichText::new("48 kHz  ·  Stereo").color(DIM).size(12.));
                        ui.separator();
                        if let Some(v) = self.status_data()["speed"].as_f64() {
                            ui.colored_label(TEAL, format!("{v:.3}× rate"));
                        }
                        ui.label(
                            RichText::new(if self.project.board == "seed3" {
                                "Daisy Seed3"
                            } else {
                                "Seed2 DFM"
                            })
                            .color(DIM),
                        );
                    });
                });
                if e > 0. {
                    ui.separator();
                    ui.set_min_height(22. + 148. * e);
                    if self.drawer == 3 {
                        self.audio.scope_ui(ui, 124. * e);
                    } else if self.drawer > 0 {
                        ScrollArea::vertical()
                            .id_salt(("console", self.drawer))
                            .stick_to_bottom(self.drawer != 2)
                            .max_height(124. * e)
                            .show(ui, |ui| {
                                if self.drawer == 2 {
                                    if !self.fault.is_empty(){
                                        ui.colored_label(RED,&self.fault);
                                        if let Some(job) = self.retry_job {
                                            let label = if job == "render" { "Retry Render" } else { "Retry Run" };
                                            if self.ready && !self.live && self.busy.is_empty() && ui.button(label).clicked() {
                                                self.execute(job);
                                            }
                                        }
                                    }
                                    if let Some(dir)=distribution::data(){
                                        ui.label("Sanitized startup records in %LOCALAPPDATA% / SeedBench / diagnostics");
                                        if ui.button("Open diagnostics folder").clicked(){
                                            #[cfg(windows)]
                                            if let Some(root)=std::env::var_os("SystemRoot") {
                                                let _=std::process::Command::new(std::path::PathBuf::from(root).join("explorer.exe")).arg(dir.join("diagnostics")).spawn();
                                            }
                                            #[cfg(not(windows))]
                                            let _=dir;
                                        }
                                    }
                                    let health = &self.status_data()["health"];
                                    if !health.is_null() {
                                        ui.monospace(format!("{health:#}"));
                                    }
                                } else {
                                    for line in if self.drawer == 4 {
                                        &self.events
                                    } else {
                                        &self.messages
                                    } {
                                        ui.monospace(line);
                                    }
                                }
                            });
                    }
                }
            });
        let wide = self.prefs.expanded;
        SidePanel::left("rail")
            .resizable(false)
            .exact_width(if wide { 156. } else { 56. })
            .frame(Frame::new().fill(BAR))
            .show(ctx, |ui| {
                ui.add_space(12.);
                for (i, title) in TABS.iter().chain([&"Expand rail"]).enumerate() {
                    let (r, h) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 44.), Sense::click());
                    let c = if self.tab == i {
                        TEAL
                    } else if h.hovered() {
                        FG
                    } else {
                        DIM
                    };
                    if i == self.tab || h.hovered() {
                        fill(
                            ui.painter(),
                            r.shrink2(vec2(6., 1.)),
                            6,
                            if self.tab == i { rgb(0x203a39) } else { SOFT },
                        );
                    }
                    if i == self.tab {
                        fill(
                            ui.painter(),
                            Rect::from_center_size(r.left_center() + vec2(1., 0.), vec2(3., 22.)),
                            2,
                            TEAL,
                        )
                    }
                    glyph(
                        ui.painter(),
                        r.left_center() + vec2(28., 0.),
                        if i == 5 { 29 } else { i + 1 },
                        c,
                    );
                    let text = if i == 5 && wide { "Collapse" } else { *title };
                    if wide {
                        label(
                            ui.painter(),
                            r.left_center() + vec2(50., 0.),
                            LEFT,
                            text,
                            14.,
                            c,
                        )
                    }
                    if h.clicked() {
                        if i == 5 {
                            self.prefs.expanded = !wide;
                        } else {
                            self.tab = i;
                            self.bench.menu = None;
                            self.audio.play = false;
                        }
                    }
                    h.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, text));
                    h.on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(text);
                    if i == 4 {
                        ui.add_space(8.);
                        ui.separator();
                    }
                }
            });
        CentralPanel::default()
            .frame(Frame::new().fill(BG))
            .show(ctx, |ui| match self.tab {
                0 => self.workbench(ui),
                1 => self.sound(ui),
                _ => self.inspect(ui),
            });
        if !self.dialog.is_empty() {
            let op = self.dialog.clone();
            Window::new(match op.as_str() {
                "image" => "SeedBench   /   Load firmware (.elf)",
                "open" => "SeedBench   /   Open project (.daisy)",
                "save" => "SeedBench   /   Save project (.daisy)",
                "audio" => "SeedBench   /   Open audio (.wav)",
                "export" => "SeedBench   /   Export audio (.wav)",
                _ => "SeedBench   /   Select file",
            })
            .anchor(MID, Vec2::ZERO)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label("Absolute local path   •   Only open trusted files");
                ui.add(TextEdit::singleline(&mut self.path).desired_width(500.));
                if op == "save" {
                    ui.label("Use a .daisy file beside its assets. Existing files are replaced.");
                }
                ui.horizontal(|ui| {
                    if action(ui, "Continue", true).clicked()
                        || ctx.input(|i| i.key_pressed(Key::Enter))
                    {
                        self.accept_path(&op);
                    }
                    if ui.button("Cancel").clicked() || ctx.input(|i| i.key_pressed(Key::Escape)) {
                        self.dialog.clear();
                    }
                });
            });
        }
    }
}
impl eframe::App for Studio {
    fn raw_input_hook(&mut self, _ctx: &Context, input: &mut eframe::egui::RawInput) {
        if self.qa.mode == "--perf-qa" {
            self.test_pointer(input);
        }
    }
    fn on_exit(&mut self) {
        if self.live {
            self.monitor_stop();
        }
        // eframe invokes this hook before disposing its painter. Give the
        // DX12 software adapter time to finish the last queued presentation.
        if let Some(device) = self.software_device.take() {
            distribution::mark("software-drain-begin");
            match device.poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(20)),
            }) {
                Ok(_) => distribution::mark("software-drain-finished"),
                Err(e) => eprintln!("Software queue drain failed: {e}"),
            }
        }
    }

    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        #[cfg(windows)]
        if self.qa.mode.is_empty() {
            self.placement.update(_frame, ctx, &mut self.local);
        }
        let t = Instant::now();
        while let Some(r) = self.bridge.poll() {
            self.receive(r)
        }
        self.analysis.poll(ctx);
        if self.live
            && (ctx.input(|i| i.key_pressed(Key::F6))
                || (self.monitor.stopping && self.busy.is_empty()))
        {
            self.monitor_stop();
        }
        if self.qa.mode.is_empty()
            && (self.local.welcomed || (!self.source_intro && distribution::root().is_none()))
            && self.dialog.is_empty()
            && !ctx.wants_keyboard_input()
            && !self.local.failed
            && self.busy.is_empty()
        {
            let key = |k| ctx.input(|i| i.modifiers.is_none() && i.key_pressed(k));
            if self.live
                && self.tab == 0
                && self.artifact == "example:controls"
                && key(Key::F9)
                && ctx.input(|i| {
                    !i.events.iter().any(|ev| {
                        matches!(
                            ev,
                            Event::Key {
                                key: Key::F9,
                                repeat: true,
                                ..
                            }
                        )
                    })
                })
            {
                if let Some(i) = self
                    .project
                    .parts
                    .iter()
                    .position(|p| p.id == "bypass" && p.kind == "toggle")
                {
                    let on = self.project.parts[i].value != true;
                    distribution::mark("bypass-key");
                    self.control(i, json!(on), false);
                }
            }
            if !self.live && self.ready && self.analysis.available() {
                let ctrl = |k| {
                    ctx.input(|i| {
                        i.modifiers.ctrl
                            && !i.modifiers.alt
                            && !i.modifiers.shift
                            && i.key_pressed(k)
                    })
                };
                if key(Key::F10) || ctrl(Key::P) {
                    self.example("passthrough");
                } else if key(Key::F11) {
                    self.tab = 1;
                    self.execute("render");
                } else if (key(Key::F12) || ctrl(Key::J)) && !self.stats.is_null() {
                    self.ask("export");
                } else if ctrl(Key::S) {
                    self.ask("save");
                } else if ctrl(Key::O) {
                    self.ask("open");
                } else if ctrl(Key::K) {
                    self.quick_analysis(ctx);
                } else if ctrl(Key::E) {
                    self.analysis.export_report(ctx);
                }
            }
            if key(Key::F5) && !self.live && !self.offline {
                self.execute("start");
            }

            if self.live
                && self.tab == 0
                && self.artifact == "example:controls"
                && (key(Key::F7) || key(Key::F8))
            {
                if let Some(i) = self
                    .project
                    .parts
                    .iter()
                    .position(|p| p.id == "gain" && p.kind == "pot")
                {
                    distribution::mark(if key(Key::F7) {
                        "gain-low-key"
                    } else {
                        "gain-high-key"
                    });
                    self.control(i, json!(if key(Key::F7) { 0.0 } else { 1.0 }), false);
                }
            }
        }
        let mini = ctx.input(|i| i.viewport().minimized == Some(true));
        let scope = !mini && !self.paused && (self.tab == 1 || self.drawer == 3);
        if self.live {
            self.bench.edit = false;
            self.bench.pending = None;
            self.bench.anchor = None;
            self.bench.wire_mode = false;
        }
        if self.live && self.busy.is_empty() {
            let poll = Duration::from_millis(if mini || self.paused { 1000 } else { 300 });
            if !self.poll && self.last_status.elapsed() >= poll {
                self.poll = self
                    .bridge
                    .send(json!({"op":"status","compact":self.qa.mode.is_empty()}));
                self.last_status = t;
            }
            if !self.tap && scope && self.last_tap.elapsed() >= Duration::from_millis(48) {
                self.tap = self.bridge.send(json!({"op":"samples","lane":"scope"}));
                self.last_tap = t;
            }
            ctx.request_repaint_after(if scope {
                Duration::from_millis(48)
            } else {
                // egui subtracts predicted frame time from its wake deadline.
                poll.saturating_sub(self.last_status.elapsed()) + Duration::from_millis(17)
            });
        }
        if !mini {
            self.tex.sweep(ctx);
            self.shell(ctx)
        }
        self.welcome(ctx);
        self.audio_setup(ctx);
        show_guide(ctx);
        self.finish_input(ctx);
        self.test_tick(ctx, t);
        if self.first_frame {
            self.first_frame = false;
            distribution::mark("first-frame-submitted");
        }
    }
}

/// Local help never opens a shell or follows project-supplied paths.
fn show_guide(ctx: &Context) {
    let key = Id::new("guide");
    let Some(mut tab) = ctx.data_mut(|d| d.get_temp::<usize>(key)) else {
        return;
    };
    let mut open = true;
    Window::new("SeedBench  /  Help").open(&mut open).default_size([560., 410.])
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (i, label) in ["First steps","Firmware","Timing","Notices"].iter().enumerate() {
                    ui.selectable_value(&mut tab,i,*label);
                }
            });
            ui.separator();
            ScrollArea::vertical().id_salt(("guide",tab)).show(ui, |ui| {
                match tab {
                    0 => {
                        ui.heading("Gain & Bypass");
                        ui.label("Choose controls from Project. Run starts the ARM program. Drag Gain vertically or toggle Bypass. Stop before editing the board.");
                        ui.label("In Audio, import a 48 kHz stereo PCM16 WAV up to two minutes. Render offline to export. Use Audio setup to select an endpoint, open muted, then unmute at low volume.");
                        ui.label("Save the project in Documents and keep its ELF and WAV beside it. Reopen it from Project.");
                    }
                    1 => {
                        ui.heading("Seed3 and Seed2 DFM");
                        ui.label("Load a trusted ARM ELF built for the supported STM32H750 memory map. Internal flash, SRAM and QSPI applications use modeled startup. USB and complete bootloader execution are unsupported.");
                        ui.label("Check Memory for placement and Debug for registers. Use the wiring tools to match the pins in your program. A silent GPIO example can still run.");
                        ui.label("For a display problem, start SeedBench.exe --software. If the backend stops, use Reconnect. Save work before reinstalling.");
                    }
                    2 => {
                        ui.heading("Experimental performance analysis");
                        ui.label("Choose Performance and start with Standard. Each capture restarts firmware in a separate process. Quick limits coverage. Detailed increases the observation window and sample budget.");
                        ui.label("Use the estimates to compare scenarios. Only physical measurements can establish timing on your hardware.");
                    }
                    _ => {
                        ui.heading(concat!("SeedBench ",env!("CARGO_PKG_VERSION")));
                        ui.label("Original SeedBench work is licensed under Apache-2.0. Third-party terms apply separately.");
                        ui.label("SeedBench is an independent community project. Neither Electrosmith nor Antmicro sponsors, endorses or is affiliated with this project. Names and trademarks belong to their respective owners.");
                        if let Some(root)=distribution::root(){
                            ui.label("The licenses folder includes source and runtime replacement instructions.");
                            if ui.button("Open licenses and source information").clicked(){
                                let _=std::process::Command::new("explorer.exe").arg(root.join("licenses")).spawn();
                            }
                        }
                        let cached = ctx.data_mut(|d| d.get_temp::<std::sync::Arc<String>>(key.with("text")));
                        let text = cached.unwrap_or_else(|| {
                            use std::io::Read;
                            let mut buf=Vec::new();
                            let file=match distribution::root() {
                                Some(p) => std::fs::File::open(p.join("THIRD_PARTY_NOTICES.txt")),
                                None => std::fs::File::open("THIRD_PARTY_NOTICES.md"),
                            }.ok();
                            let content=file.and_then(|f|f.take(2_000_001).read_to_end(&mut buf).ok())
                              .filter(|n|*n<=2_000_000).and_then(|_|String::from_utf8(buf).ok())
                              .unwrap_or_else(||"See THIRD_PARTY_NOTICES.txt and licenses in the distribution.".to_string());
                            let t=std::sync::Arc::new(content);
                            ctx.data_mut(|d|d.insert_temp(key.with("text"),t.clone()));
                            t
                        });
                        ui.add(Label::new(text.as_str()).wrap().selectable(true));
                    }
                }
            });
        });
    ctx.data_mut(|d| {
        if open {
            d.insert_temp(key, tab);
        } else {
            d.remove::<usize>(key);
            d.remove::<std::sync::Arc<String>>(key.with("text"));
        }
    });
}
