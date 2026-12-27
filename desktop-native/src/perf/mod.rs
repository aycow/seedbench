//! Native, opt-in analysis. No capture on tab selection.
use super::*;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
#[path = "../../../timing/src/evidence.rs"]
mod evidence;
mod worker;
use worker::{Flight, Record, Work};
mod contract;
mod controls;
mod details;
mod inspection;
mod inspector;
mod lab;
mod plots;
mod soak;
mod timeline;
mod workspace;
#[derive(Default)]
pub(crate) struct Analyzer {
    current: Option<Arc<Record>>,
    other: Option<Arc<Record>>,
    flight: Option<Flight>,
    message: String,
    storage: Option<StorageStop>,
    last_ms: u64,
    page: usize,
    sub: usize,
    drawer: usize,
    preset: usize,
    custom_ms: u32,
    limit: u32,
    budget: u32,
    profile: Value,
    start_drag: usize,
    selected: usize,
    ix: usize,
    offset: usize,
    zoom: f32,
    range: (usize, usize),
    search: String,
    order: usize,
    fn_sel: String,
    metric: usize,
    cache: usize,
    name: String,
    keep: bool,
    history: Vec<(String, Value)>,
    rename: String,
    remove: String,
    source: String,
    dest: usize,
    rate: u32,
    frames: u32,
    mhz: u32,
    focus: String,
    extra: bool,
    file_op: String,
    path: String,
    lab: Option<lab::Lab>,
    ws: workspace::Workspace,
    trace_view: bool,
}
struct StorageStop {
    firmware: String,
    board: String,
    observed: u64,
    dropped: u64,
    budget_mib: u64,
    prefix: Option<worker::Temp>,
    retry: Option<(u32, u32)>,
}

impl StorageStop {
    fn from_status(req: &Value, status: &Value) -> Option<Self> {
        if status["code"] != "trace_storage"
            || status["phase"] != "capture"
            || status["complete"] != false
            || status["state"] != "error"
        {
            return None;
        }
        let budget_mib = status["budget_bytes"].as_u64()? / (1 << 20);
        let retry = &status["retry"];
        let retry = retry["ticks"]
            .as_u64()
            .zip(retry["budget"].as_u64())
            .filter(|(slots, mib)| {
                (1..=30000).contains(slots)
                    && (1..=budget_mib.min(8)).contains(mib)
                    && retry["ms"] == 1
                    && retry["callbacks"] == 0
                    && retry["preset"] == "custom"
            })
            .map(|(slots, mib)| (slots as u32, mib as u32));
        Some(Self {
            firmware: req["expected"].as_str()?.to_owned(),
            board: req["board"].as_str()?.to_owned(),
            observed: status["observed_slots"].as_u64()?,
            dropped: status["drops"].as_u64()?,
            budget_mib,
            prefix: None,
            retry,
        })
    }
}

const PRESETS: [&str; 4] = ["Quick", "Standard", "Detailed", "Custom"];
fn profile() -> Value {
    serde_json::from_str(include_str!("../../../timing/profiles/h750.json")).unwrap()
}
fn small(s: &str, n: usize) -> String {
    let mut it = s.chars();
    let mut t = it.by_ref().take(n).collect::<String>();
    if it.next().is_some() {
        t.push('…')
    }
    t
}
fn short(s: &str) -> String {
    let mut rest = s
        .strip_prefix("_ZN")
        .or_else(|| s.strip_prefix("_Z"))
        .unwrap_or_default()
        .trim_start_matches(['K', 'V']);
    let mut names = vec![];
    while !rest.is_empty() {
        let n = rest.bytes().take_while(u8::is_ascii_digit).count();
        let Ok(k) = rest[..n].parse::<usize>() else {
            break;
        };
        rest = &rest[n..];
        let Some(name) = rest.get(..k) else { break };
        names.push(name);
        rest = &rest[k..]
    }
    if names.is_empty() {
        s.into()
    } else {
        names[names.len().saturating_sub(2)..].join("::")
    }
}
fn n(v: &Value) -> u64 {
    v.as_u64().unwrap_or(0)
}
fn val(v: &Value) -> String {
    v.as_f64()
        .map(|x| {
            if x.fract().abs() < 0.001 {
                format!("{x:.0}")
            } else {
                format!("{x:.1}")
            }
        })
        .unwrap_or_else(|| "—".into())
}
fn pct(x: f32) -> String {
    if x > 0. && x < 0.001 {
        "<0.1%".into()
    } else {
        format!("{:.1}%", x * 100.)
    }
}
fn plate(ui: &mut Ui, w: f32, f: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(BAR)
        .corner_radius(8.)
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_width((w - 32.).max(60.));
            ui.with_layout(Layout::top_down(Align::Min), f);
        });
}
fn title(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).strong().size(16.));
}
fn hint(ui: &mut Ui, s: impl ToString) {
    ui.add(Label::new(RichText::new(s.to_string()).size(13.).color(DIM)).wrap());
}
fn tabs(ui: &mut Ui, active: &mut usize, labels: &[&str]) -> bool {
    let old = *active;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        for (i, s) in labels.iter().enumerate() {
            if ui
                .selectable_label(
                    *active == i,
                    RichText::new(*s).color(if *active == i { TEAL } else { DIM }),
                )
                .clicked()
            {
                *active = i
            }
        }
    });
    *active != old
}
fn amount(ui: &mut Ui, k: &str, x: impl ToString) {
    row(ui, k, x, FG)
}
fn choose(ui: &mut Ui, id: &str, a: &mut usize, values: &[&str]) {
    ComboBox::from_id_salt(id)
        .selected_text(values.get(*a).copied().unwrap_or("Choose"))
        .show_ui(ui, |ui| {
            for (i, x) in values.iter().enumerate() {
                ui.selectable_value(a, i, *x);
            }
        });
}
impl Analyzer {
    pub(crate) fn standard() -> Self {
        let mut a = Self::default();
        a.preset = 1;
        a
    }
    fn reset(&mut self) {
        self.ws.reset_run();
        self.selected = 0;
        self.ix = 0;
        self.sub = 0;
        self.zoom = 1.;
        self.offset = 0;
        self.range = (0, 0);
        self.search.clear();
        self.focus.clear();
        self.fn_sel.clear();
        self.source.clear();
        self.frames = 0;
    }
    fn open(&mut self, page: usize, sub: usize) {
        self.page = page;
        self.sub = sub;
        self.drawer = 0;
    }
    fn replay(&mut self, ctx: &Context, profile: Value) {
        if let Some(t) = self.current.as_ref().and_then(|a| a.trace.as_ref()) {
            self.drawer = 0;
            self.start(
                Work::Run(
                    json!({"schema":1,"trace":t,"profile":profile,"sensitivity":false}),
                    true,
                ),
                ctx,
            )
        } else {
            self.message = "Replay requires a retained trace. Capture again or open a trace.".into()
        }
    }
    pub(crate) fn available(&self) -> bool {
        self.flight.is_none() && self.file_op.is_empty()
    }
    pub(crate) fn export_report(&mut self, ctx: &Context) {
        if self.current.is_none() {
            return;
        }
        #[cfg(windows)]
        if distribution::root().is_some() {
            distribution::mark("dialog-report");
            if let Some(path) = distribution::choose("events") {
                if let Some(r) = &self.current {
                    self.start(Work::Write(PathBuf::from(path), r.data.clone()), ctx);
                }
            }
            return;
        }
        self.file("Export report");
    }
    fn file(&mut self, op: &str) {
        self.file_op = op.to_string();
        self.path.clear();
    }
    fn file_prompt(&mut self, ctx: &Context) {
        if self.file_op.is_empty() {
            return;
        }
        let op = self.file_op.clone();
        Window::new(&op)
            .collapsible(false)
            .resizable(false)
            .anchor(MID, Vec2::ZERO)
            .show(ctx, |ui| {
                hint(
                    ui,
                    "Trusted local files only   /   Export to a new filename",
                );
                ui.horizontal(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.path)
                            .desired_width(390.)
                            .hint_text("Absolute path"),
                    );
                    #[cfg(windows)]
                    if ui.button("Browse…").clicked() {
                        if let Some(p) = distribution::choose(if op == "Replay trace" {
                            "trace"
                        } else if op.starts_with("Export") {
                            "events"
                        } else {
                            "replay"
                        }) {
                            self.path = p
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if action(ui, "Continue", true).clicked() && !self.path.is_empty() {
                        let p = PathBuf::from(&self.path);
                        self.file_op.clear();
                        let work = match op.as_str() {
                            "Replay trace" => {
                                Work::Run(json!({"schema":1,"trace":p,"sensitivity":true}), false)
                            }
                            "Import profile" => Work::Profile(p),
                            "Export profile" => Work::Write(p, Arc::new(self.profile.clone())),
                            "Export report" => {
                                if let Some(x) = &self.current {
                                    Work::Write(p, x.data.clone())
                                } else {
                                    return;
                                }
                            }
                            _ => Work::Load(p, op == "Compare report"),
                        };
                        self.start(work, ctx);
                    }
                    if ui.button("Cancel").clicked() {
                        self.file_op.clear();
                    }
                });
            });
    }
    fn history_ui(&mut self, ui: &mut Ui) {
        title(ui, "Local analyses");
        hint(
            ui,
            "12 saved entries maximum. Only explicit saves persist. Remove entries to free space.",
        );
        if let Some(x) = self.current.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.add(TextEdit::singleline(&mut self.name).char_limit(76));
                if x.trace.is_some() {
                    ui.checkbox(&mut self.keep, "Keep replayable trace");
                }
                if ui.button("Save analysis").clicked() {
                    self.start(
                        Work::Save(x.clone(), self.name.clone(), self.keep && x.trace.is_some()),
                        ui.ctx(),
                    )
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            for op in ["Open report", "Compare report", "Replay trace"] {
                if ui.button(op).clicked() {
                    self.file(op)
                }
            }
        });
        ui.separator();
        let mut job = None;
        for (id, m) in &self.history {
            ui.push_id(id, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(small(&txt(&m["name"]), 34));
                    hint(
                        ui,
                        format!(
                            "{}  /  {}",
                            small(&txt(&m["hash"]), 9),
                            if m["trace"] == true {
                                "Trace"
                            } else {
                                "Summary"
                            }
                        ),
                    );
                    for (op, alt) in [("Open", false), ("Compare", true)] {
                        if ui.button(op).clicked() {
                            job = Some(Work::Load(
                                PathBuf::from("out/analysis-history")
                                    .join(id)
                                    .join("report.json"),
                                alt,
                            ));
                            self.drawer = 0
                        }
                    }
                    if ui.button("Rename").clicked() {
                        self.rename = id.clone();
                        self.name = txt(&m["name"]);
                    }
                    if ui
                        .button(if self.remove == *id {
                            "Confirm removal"
                        } else {
                            "Remove"
                        })
                        .clicked()
                    {
                        if self.remove == *id {
                            job = Some(Work::Remove(id.clone()))
                        } else {
                            self.remove = id.clone()
                        }
                    }
                });
                if self.rename == *id {
                    ui.horizontal(|ui| {
                        ui.add(TextEdit::singleline(&mut self.name).char_limit(76));
                        if ui.button("Apply name").clicked() {
                            job = Some(Work::Rename(id.clone(), self.name.clone()));
                            self.rename.clear()
                        }
                    });
                }
            });
        }
        if let Some(j) = job {
            self.start(j, ui.ctx())
        }
    }
    fn close_run(&mut self) {
        if self.flight.is_none() {
            self.current = None;
            self.other = None;
            self.reset();
            self.page = 0;
            self.drawer = 0;
            self.message.clear();
            self.storage = None;
        }
    }
    fn use_bounded(&mut self) {
        let (slots, mib) = self
            .storage
            .as_ref()
            .and_then(|s| s.retry)
            .unwrap_or((30_000, 8));
        self.preset = 3;
        self.ws.legacy = true;
        self.custom_ms = 1;
        self.limit = slots;
        self.budget = mib;
        self.storage = None;
    }
    // This strip stays outside all scrolling panels, including the model drawer.
    fn status_ui(
        &mut self,
        ui: &mut Ui,
        cur: Option<&Record>,
        hash: &str,
        board: &str,
        ready: bool,
        no_callback: bool,
    ) -> bool {
        let mut launch = false;
        if self
            .storage
            .as_ref()
            .is_some_and(|s| s.firmware != hash || s.board != board)
        {
            self.storage = None;
        }
        if let Some(x) = cur.filter(|r| r.series.is_some() && !self.trace_view) {
            let m = &x.data["m30"];
            ui.horizontal_wrapped(|ui| {
                if m["available"] == true {
                    ui.colored_label(
                        TEAL,
                        format!(
                            "{}  ·  400 MHz  ·  {}  ·  Experimental hardware-calibrated estimate",
                            txt(&m["hardware_profile"]),
                            txt(&m["model_version"])
                        ),
                    );
                    if !workspace::qualified(m) {
                        ui.colored_label(GOLD, "Deadline evidence insufficient");
                    }
                    if x.data["desktop"]["preset"] == "quick"
                        || x.data["session"]["preset"] == "quick"
                    {
                        ui.colored_label(GOLD, "Quick   ·   Limited coverage");
                    }
                } else {
                    ui.colored_label(
                        GOLD,
                        "Timing unavailable   ·   Check evidence & limitations",
                    );
                }
                if self.flight.is_some() || !self.message.is_empty() {
                    ui.label("Viewing saved result");
                }
            });
        } else if let Some(x) = cur {
            let ev = &x.data["timing_evidence"];
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.;
                if ev["storage_limited"] == true {
                    ui.colored_label(GOLD, "Partial trace · Storage limit");
                }
                ui.colored_label(GOLD, format!("Experimental   /   {}", txt(&ev["title"])));
                if let Some(k) = ev["unpriced_device_events"].as_u64() {
                    if k > 0 {
                        ui.colored_label(GOLD, format!("{k} unpriced device requests"));
                    }
                }
                ui.label("Hardware headroom unavailable");
                if ui.small_button("Evidence").clicked() {
                    self.drawer = 2;
                }
            });
        } else if self.ws.legacy {
            ui.colored_label(
                GOLD,
                "Experimental timing   /   Hardware calibration pending",
            );
        }
        if !self.message.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(GOLD, small(&self.message, 148))
                    .on_hover_text(&self.message);
                if ready
                    && self.flight.is_none()
                    && self.message != "Export saved"
                    && ui.small_button("Retry").clicked()
                {
                    launch = true;
                }
                if ui.small_button("Dismiss").clicked() {
                    self.message.clear()
                }
            });
        }
        if let Some(stop) = &self.storage {
            let mut retry = false;
            let mut edit = false;
            let mut dismiss = false;
            let mut replay = false;
            ui.horizontal_wrapped(|ui| {
                let warning = format!("Capture incomplete   /   {} MiB storage limit",stop.budget_mib);
                ui.colored_label(GOLD,warning);
                hint(ui,format!("{} recorded slots · {} dropped events",stop.observed,stop.dropped));
                if let Some((slots,mib))=stop.retry {
                    let details=format!("Up to 1 ms, {slots} slots and {mib} MiB. Uses the loaded project.");
                    retry=ui.add_enabled(ready, Button::new("Retry shorter")).on_hover_text(details).clicked();
                }
                edit=ui.button("Edit limits").clicked();
                if stop.prefix.is_some(){
                    let details="Open the verified part of the incomplete trace. This replaces the displayed result.";
                    replay=ui.button("Replay prefix").on_hover_text(details).clicked();
                }
                dismiss=ui.small_button("Dismiss").clicked();
            });
            if replay {
                if let Some(StorageStop {
                    prefix: Some(guard),
                    firmware,
                    ..
                }) = self.storage.take()
                {
                    self.start(Work::ReplayPrefix(guard, firmware), ui.ctx());
                }
            } else if edit || retry {
                if self.storage.as_ref().is_some_and(|s| s.retry.is_some()) {
                    self.use_bounded();
                } else {
                    self.storage = None;
                }
                if retry {
                    launch = true
                } else {
                    self.drawer = 1
                }
            }
            if dismiss {
                self.storage = None;
            }
        } else if ready
            && self.flight.is_none()
            && no_callback
            && self.preset != 3
            && self.drawer == 0
        {
            ui.horizontal_wrapped(|ui| {
                hint(
                    ui,
                    "No unique audio callback symbol. A busy loop can fill trace storage.",
                );
                if ui.button("Use 30,000 slots").clicked() {
                    self.use_bounded();
                    self.drawer = 1;
                }
            });
        }
        if self.storage.is_some()
            || self.message.contains("cancelled")
            || self.message.starts_with("Analysis stopped")
        {
            if let Some(x) = cur {
                hint(
                    ui,
                    format!(
                        "Showing previous report   /   {}   ·   {}",
                        small(&x.label, 28),
                        small(&txt(&x.data["session"]["analyzed_utc"]), 19)
                    ),
                );
            }
        }
        launch
    }
    fn capture_ui(&mut self, ui: &mut Ui) {
        title(ui, "Capture settings");
        tabs(ui, &mut self.preset, &PRESETS);
        hint(
            ui,
            [
                "5 callbacks   /   short DSP check",
                "10 callbacks   /   representative work",
                "25 callbacks   /   longer memory and interrupt history",
                "Bound a capture by time and instruction count",
            ][self.preset],
        );
        ui.horizontal_wrapped(|ui| {
            if ui.button("Use 30,000 slots").clicked() {
                self.storage = None;
                self.use_bounded();
            }
            hint(
                ui,
                "For busy loops or missing callback symbols. Up to 1 ms with an 8 MiB cap.",
            );
        });
        if self.preset == 3 {
            if self.custom_ms == 0 {
                self.custom_ms = 8;
                self.limit = 1000000;
                self.budget = 16
            }
            ui.horizontal_wrapped(|ui| {
                for (k, v, max) in [
                    ("ms", &mut self.custom_ms, 100),
                    ("slots", &mut self.limit, 20000000),
                    ("MiB", &mut self.budget, 128),
                ] {
                    ui.add(DragValue::new(v).range(1..=max).suffix(format!(" {k}")));
                }
            });
        }
        hint(ui,"Fresh virtual boot using the loaded image and current wiring. Presets without a known callback use a bounded 1 ms, 30,000-slot sample. Custom limits remain available. Live state and prior control gestures are not restored.");
        hint(ui,"Detailed observation can slow the capture by 85× or more. Stop live playback for consistent host measurements.");
    }
}
impl Studio {
    pub(crate) fn quick_analysis(&mut self, ctx: &Context) {
        self.tab = 2;
        self.analysis.preset = 0;
        self.analysis.ws.legacy = false;
        self.request_analysis(ctx);
    }
    fn request_analysis(&mut self, ctx: &Context) {
        let a = &mut self.analysis;
        if !self.ready || a.flight.is_some() {
            return;
        }
        let mut req = json!({"schema":1,"elf":self.artifact,"sha256":self.project.hash,"expected":self.project.hash,"board":self.project.board,"preset":PRESETS[a.preset].to_lowercase(),"hardware":self.project.panel(),"input":self.clip,"profile":if a.profile.is_null(){profile()}else{a.profile.clone()},"sensitivity":true});
        if !a.ws.legacy {
            a.extend_request(&mut req);
        } else if a.preset == 3 {
            req["callbacks"] = json!(0);
            req["ms"] = json!(a.custom_ms.max(1));
            req["ticks"] = json!(a.limit.max(1));
            req["budget"] = json!(a.budget.max(1))
        }
        // A boot loop without a known audio callback cannot reach the callback cap.
        // Keep explicit custom settings intact and record the actual limits in the request.
        if a.ws.legacy && a.preset != 3 && self.mem["audio_callback"] == 0 {
            req["preset"] = json!("custom");
            req["callbacks"] = json!(0);
            req["ms"] = json!(1);
            req["ticks"] = json!(30_000);
            req["budget"] = json!(8);
        }
        a.drawer = 0;
        distribution::mark("analysis-started");
        a.start(Work::Run(req, false), ctx)
    }
    pub(crate) fn performance_workspace(&mut self, ui: &mut Ui) {
        let mut launch = false;
        let mut legacy = false;
        let mut go = None;
        let mut run_old = false;
        let profile_ready = !self.live && self.ready && self.busy.is_empty();
        let a = &mut self.analysis;
        if a.profile.is_null() {
            a.profile = profile()
        }
        let cur = a.current.clone();
        let extended = cur.as_ref().is_some_and(|x| x.series.is_some());
        let stale = cur.as_ref().is_some_and(|x| {
            !workspace::current(
                &x.data,
                &self.project.hash,
                &self.project.board,
                &self.project.panel(),
                &self.clip,
            )
        });
        let margin = if ui.available_height() < 720. {
            Margin::symmetric(18, 8)
        } else {
            Margin::symmetric(22, 14)
        };
        Frame::new().inner_margin(margin).show(ui,|ui|{
            launch=a.toolbar(ui,self.ready,cur.as_deref());
            launch |= a.status_ui(ui,cur.as_deref(),&self.project.hash,&self.project.board,self.ready,self.mem["audio_callback"]==0);
            if stale{
                ui.colored_label(GOLD,"Different or unverified project state   ·   Captured run only");
            }else if let Some(x)=&cur{
                if x.data["scenario"]!=a.profile{ui.colored_label(GOLD,"Settings changed   ·   Results use the previous trace profile");}
            }
            if !a.ws.legacy&&self.project.board!="seed3"{
                ui.colored_label(GOLD,"State-aware estimates require Seed3. You can still analyze the original trace.");
            }
            if a.drawer!=0{
                a.inspector(ui,cur.as_deref());
                return
            }
            if a.page==5{
                ui.horizontal_wrapped(|ui|{
                    if ui.button("‹  Overview").clicked(){a.open(0,0);a.ws.page=0;}
                    if ui.add_enabled(profile_ready,Button::new("Capture instruction profile")).clicked(){run_old=true}
                    hint(ui,"240 ms cold profile  /  reset pins");
                });
                legacy=!self.profile.is_null();
                return
            }
            if extended&&!a.trace_view{
                if tabs(ui,&mut a.ws.page,&workspace::VIEWS){a.ws.pane=0;}
            }else if cur.is_some()&&tabs(ui,&mut a.page,&["Overview","Execution","Memory & Bus","Audio Timing","Optimizations"]){
                a.sub=0;
            }
            let id=("analysis",a.page,a.sub,a.ws.page,a.ws.pane);
            ScrollArea::vertical().id_salt(id).auto_shrink([false,false]).show(ui,|ui|{
                ui.add_space(6.);
                let Some(x)=cur else{
                    controls::empty(ui,a.flight.is_some(),a.ws.legacy);
                    return
                };
                let r=x.data.as_ref();
                if let Some(series)=x.series.as_ref().filter(|_|!a.trace_view){
                    let m=&r["m30"];
                    if (stale || m["available"]!=true) && !(a.ws.page==5&&a.ws.pane==1){
                        workspace::unavailable(ui,m,stale);
                        return
                    }
                    match a.ws.page{
                        0 if !workspace::qualified(m)=>a.ws.diagnostic(ui,m,series),
                        0=>a.ws.overview(ui,m,series),
                        1=>a.ws.timeline(ui,m,series),
                        2=>run_old=a.ws.hotspots(ui,m,&self.profile,profile_ready),
                        3=>a.ws.execution(ui,m),
                        4=>go=a.ws.memory(ui,r),
                        _=>a.optimization(ui,&x)
                    }
                    return
                }
                if a.page==1&&a.sub==1{
                    ui.horizontal_wrapped(|ui|{
                        if ui.add_enabled(profile_ready,Button::new("Capture stack profile")).clicked(){run_old=true}
                        hint(ui,"Separate 240 ms cold boot with reset pins. Stack attribution is approximate.");
                    });
                    if !self.profile.is_null(){crate::inspect::flame(ui,&self.profile["folded"]);}
                }
                match a.page{
                    0=>a.overview(ui,r,!stale),
                    1=>a.execution(ui,r),
                    2=>go=a.memory(ui,r),
                    3=>a.audio(ui,r),
                    _=>a.advice(ui,r)
                }
            });
        });
        a.file_prompt(ui.ctx());
        if launch {
            self.request_analysis(ui.ctx())
        }
        if let Some(i) = go {
            self.tab = i
        }
        if run_old {
            self.execute("profile")
        }
        if legacy {
            self.performance(ui)
        }
    }
}
impl Analyzer {
    fn toolbar(&mut self, ui: &mut Ui, ready: bool, cur: Option<&Record>) -> bool {
        let mut launch = false;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            if let Some(f) = &self.flight {
                ui.colored_label(
                    TEAL,
                    format!(
                        "{}   {:.1} s",
                        controls::phase(&f.phase),
                        f.start.elapsed().as_secs_f32()
                    ),
                );
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.cancel()
                }
            } else {
                launch = ui
                    .add_enabled_ui(ready && self.file_op.is_empty(), |ui| {
                        action(ui, "Analyze Performance", true)
                    })
                    .inner
                    .on_hover_text(
                        "Capture a fresh, separate ARM execution. Your current session continues.",
                    )
                    .clicked();
                let suffix = if self.ws.legacy { " · Trace" } else { "" };
                if ui
                    .button(format!("{} settings{suffix}", PRESETS[self.preset]))
                    .clicked()
                {
                    self.drawer = if self.drawer == 1 { 0 } else { 1 }
                }
            }
            let extended = cur.is_some_and(|x| x.series.is_some());
            if let Some(x) = cur {
                ui.separator();
                ui.label(
                    RichText::new(small(
                        &x.label,
                        if ui.available_width() > 875. { 30 } else { 24 },
                    ))
                    .strong(),
                )
                .on_hover_text(txt(&x.data["firmware"]));
                if ui.button("Compare").clicked() {
                    if extended && !self.trace_view {
                        self.open(0, 0);
                        self.ws.page = 5;
                        self.ws.pane = 1;
                    } else {
                        self.open(4, 2);
                    }
                }
                if ui
                    .add_enabled(self.available(), Button::new("Close run"))
                    .on_hover_text(
                        "Release this temporary analysis. Explicit saves stay in History.",
                    )
                    .clicked()
                {
                    self.close_run();
                }
                if ui
                    .add_enabled(self.available(), Button::new("Export"))
                    .clicked()
                {
                    self.file("Export report")
                }
            }
            if ui
                .add_enabled(self.available(), Button::new("History"))
                .clicked()
            {
                if self.drawer == 3 {
                    self.drawer = 0
                } else {
                    self.start(Work::List, ui.ctx())
                }
            }
            ui.menu_button("Tools", |ui| {
                if extended
                    && ui
                        .button(if self.trace_view {
                            "State-aware results"
                        } else {
                            "Original trace explorer"
                        })
                        .clicked()
                {
                    self.trace_view = !self.trace_view;
                    self.open(0, 0);
                    ui.close();
                }
                if ui.button("Original trace model").clicked() {
                    self.drawer = if self.drawer == 2 { 0 } else { 2 };
                    ui.close();
                }
                if ui.button("Instruction profile").clicked() {
                    self.open(5, 0);
                    ui.close();
                }
            });
        });
        launch
    }
    fn inspector(&mut self, ui: &mut Ui, cur: Option<&Record>) {
        let mut close = false;
        ScrollArea::vertical()
            .id_salt(("inspector-perf", self.drawer))
            .show(ui, |ui| {
                plate(ui, ui.available_width(), |ui| {
                    match self.drawer {
                        1 => self.configure(ui),
                        3 => self.history_ui(ui),
                        _ => self.model_ui(ui, cur.map(|x| x.data.as_ref())),
                    }
                    close = ui.button("Close inspector").clicked()
                        || ui.input(|i| i.key_pressed(Key::Escape));
                });
            });
        if close {
            self.drawer = 0
        }
    }
}
