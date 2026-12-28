//! All untrusted files and subprocesses are handled off the render thread.
use super::*;
use std::{
    fs,
    io::Read,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};
type Res<T> = Result<T, Box<dyn std::error::Error>>;
pub(super) struct Flight {
    pub phase: String,
    pub start: Instant,
    pub stop: Arc<AtomicBool>,
    rx: mpsc::Receiver<Result<Reply, String>>,
    handle: Option<thread::JoinHandle<()>>,
}
impl Drop for Flight {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}
pub(super) enum Work {
    Run(Value, bool),
    ReplayPrefix(Temp, String),
    Load(PathBuf, bool),
    Write(PathBuf, Arc<Value>),
    Profile(PathBuf),
    List,
    Save(Arc<Record>, String, bool),
    Rename(String, String),
    Remove(String),
}
pub(super) struct Record {
    pub data: Arc<Value>,
    pub series: Option<contract::Series>,
    pub trace: Option<PathBuf>,
    temp: Option<Temp>,
    pub label: String,
}
pub(super) struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        if !self.0.as_os_str().is_empty() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
impl Drop for Record {
    fn drop(&mut self) {
        if let Some(t) = self.temp.take() {
            if std::thread::current().name() == Some("main") {
                let _ = thread::Builder::new()
                    .name("cleanup".into())
                    .spawn(move || drop(t));
            } else {
                drop(t)
            }
        }
    }
}
enum Reply {
    Stage(String),
    Storage(StorageStop),
    Report(Arc<Record>, bool),
    Done(String),
    Stored(Vec<(String, Value)>),
    Profile(Value),
}
fn bounded(path: &Path, limit: u64) -> Res<Value> {
    let mut b = vec![];
    fs::File::open(path)?.take(limit + 1).read_to_end(&mut b)?;
    if b.len() as u64 > limit {
        return Err("File exceeds the analysis limit".into());
    }
    Ok(serde_json::from_slice(&b)?)
}
fn root() -> PathBuf {
    PathBuf::from("out/analysis-history")
}
fn identity() -> String {
    format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}
fn stored(id: &str) -> Res<PathBuf> {
    if id.len() < 8 || !id.bytes().all(|c| c.is_ascii_digit() || c == b'-') {
        return Err("Invalid record".into());
    }
    let p = root().join(id);
    if p.symlink_metadata()?.file_type().is_symlink() || !p.join("meta.json").is_file() {
        return Err("Not a saved analysis".into());
    }
    Ok(p)
}
fn list() -> Res<Vec<(String, Value)>> {
    fs::create_dir_all(root())?;
    let mut a = vec![];
    for d in fs::read_dir(root())?.take(256).flatten() {
        let k = d.file_name().to_string_lossy().to_string();
        if let Ok(p) = stored(&k) {
            if let Ok(m) = bounded(&p.join("meta.json"), 16384) {
                a.push((k, m))
            }
        }
    }
    a.sort_by_key(|x| std::cmp::Reverse(x.1["saved"].as_u64().unwrap_or(0)));
    Ok(a)
}
fn write(p: &Path, v: &Value) -> Res<()> {
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(p)?;
    serde_json::to_writer(&mut f, v)?;
    f.sync_all()?;
    Ok(())
}
fn validate(r: &Value) -> Res<()> {
    let hash = r["firmware"].as_str().unwrap_or("");
    if r["scenario"]["schema"] != 1
        || r["scenario"]["processor"] != "STM32H750xB"
        || !r["scenario"]["calibration"].is_null()
        || r["schema"] != 2
        || hash.len() != 64
        || !hash.bytes().all(|x| x.is_ascii_hexdigit())
        || r["trace"]["firmware"]["sha256"] != hash
        || !r["coverage"]["slots"].is_u64()
        || !r["callback"]["samples"].is_array()
        || r["trace"]["complete"] != true
        || !r["eligibility"]["cost"]["available"].is_boolean()
        || r["eligibility"]["hardware"]["available"] != false
        || !r["scenario"].is_object()
        || items(&r["callback"]["samples"]).len() > 10000
        || items(&r["function_detail"]).len() > 1024
        || items(&r["with_memory"]["timeline"]).len() > 8192
        || r["board"].as_str().is_none()
    {
        return Err(
            "Incomplete or incompatible analysis. Open a compatible SeedBench report or replay a complete trace."
                .into(),
        );
    }
    if r["eligibility"]["cost"]["available"] == true
        && r["with_memory"].is_null()
        && r["pipeline"].is_null()
    {
        return Err("No timing evidence in this report".into());
    }
    if let Some(peak) = r["callback"]["conditional_cycles"]["max"].as_u64() {
        if items(&r["callback"]["samples"])
            .iter()
            .filter_map(|x| x["modeled"].as_u64())
            .max()
            != Some(peak)
        {
            return Err("Callback summary does not match the samples".into());
        }
    }
    for x in items(&r["callback"]["samples"]) {
        if !x["slots"].is_u64() || !(x["modeled"].is_null() || x["modeled"].is_u64()) {
            return Err("Invalid callback".into());
        }
    }
    Ok(())
}
fn execute(mut req: Value, alt: bool, cancel: &AtomicBool, notify: impl Fn(String)) -> Res<Reply> {
    let home = std::env::current_dir()?;
    let dir = home.join("out/analysis-jobs").join(identity());
    fs::create_dir_all(dir.parent().unwrap())?;
    fs::create_dir(&dir)?;
    let guard = Temp(dir.clone());
    let mut cmd = if let Some(base) = distribution::root() {
        let mut c = Command::new(base.join("runtime/python/python.exe"));
        c.args(["-I", "-B", "-X", "utf8"])
            .arg(base.join("runtime/launch.py"))
            .arg("--timing")
            .current_dir(base);
        c
    } else {
        let mut c = Command::new(if cfg!(windows) { "python" } else { "python3" });
        c.args(["-B", "-X", "utf8", "timing/session.py"]);
        req["analyzer"] = json!(home.join(if cfg!(windows) {
            "out/seedbench/SeedTiming.exe"
        } else {
            "out/seedbench/SeedTiming"
        }));
        c
    };
    let f = dir.join("request.json");
    write(&f, &req)?;
    cmd.arg(f)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    if cancel.load(Ordering::Acquire) {
        return Err("Analysis cancelled".into());
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Analysis worker unavailable · {e}"))?;
    #[cfg(windows)]
    let job = match distribution::Job::own(&child) {
        Ok(x) => x,
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e.into());
        }
    };
    let mut err = child.stderr.take().unwrap();
    let stderr = thread::spawn(move || {
        let mut buf = [0; 4096];
        let mut msg = vec![];
        while let Ok(n) = err.read(&mut buf) {
            if n == 0 {
                break;
            }
            msg.extend(&buf[..n]);
            if msg.len() > 8192 {
                msg.drain(..msg.len() - 8192);
            }
        }
        String::from_utf8_lossy(&msg).to_string()
    });
    let status = dir.join("status.json");
    let mut stage = String::new();
    let start = Instant::now();
    let result = loop {
        if cancel.load(Ordering::Acquire) || start.elapsed().as_secs() > 300 {
            #[cfg(windows)]
            drop(job);
            #[cfg(unix)]
            {
                let _ = Command::new("kill")
                    .args(["-KILL", "--", &format!("-{}", child.id())])
                    .status();
            }
            let _ = child.kill();
            let _ = child.wait();
            let _ = stderr.join();
            #[cfg(windows)]
            if let Some(base) = distribution::root() {
                use std::os::windows::process::CommandExt;
                let _ = Command::new(base.join("runtime/python/python.exe"))
                    .args(["-I", "-B", "-X", "utf8"])
                    .arg(base.join("runtime/launch.py"))
                    .arg("--reap-timing")
                    .arg(dir.join("request.json"))
                    .current_dir(base)
                    .creation_flags(0x08000000)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            return Err(if cancel.load(Ordering::Acquire) {
                "Analysis cancelled"
            } else {
                "Analysis timed out. Try a shorter window."
            }
            .into());
        }
        if let Some(x) = child.try_wait()? {
            break x;
        }
        if let Ok(v) = bounded(&status, 16384) {
            if let Some(s) = v["phase"].as_str() {
                if s != stage {
                    stage = s.chars().take(96).collect();
                    notify(stage.clone())
                }
            }
        }
        thread::sleep(Duration::from_millis(35))
    };
    #[cfg(windows)]
    drop(job);
    let msg = stderr.join().unwrap_or_default();
    if !result.success() {
        let s = bounded(&status, 16384).unwrap_or_default();
        if let Some(mut stop) = StorageStop::from_status(&req, &s) {
            if s["prefix_sha256"].is_string() && dir.join("partial.dtrace").is_file() {
                stop.prefix = Some(guard);
            }
            return Ok(Reply::Storage(stop));
        }
        if s["phase"] == "capture"
            && s["message"]
                .as_str()
                .is_some_and(|m| m.contains("timed out after"))
        {
            return Err("Firmware capture timed out. Close other workloads and retry Quick. If this repeats, check the firmware and diagnostics.".into());
        }
        return Err(format!(
            "Analysis stopped · {}",
            s["message"]
                .as_str()
                .or_else(|| msg.lines().last())
                .unwrap_or("Check firmware and capture limits.")
                .chars()
                .take(360)
                .collect::<String>()
        )
        .into());
    }
    notify("Opening verified report".into());
    let mut r = bounded(&dir.join("report.json"), 16 << 20)?;
    validate(&r)?;
    let series = contract::read(&r)?;
    if req["m30"] == true && series.is_none() {
        return Err("Missing timing screening report. Check the installed analyzer.".into());
    }
    evidence::annotate(&mut r);
    if req["expected"].is_string() && r["firmware"] != req["expected"] {
        return Err("The firmware changed. Reload it before analyzing.".into());
    }
    r["desktop"] = json!({"version":env!("CARGO_PKG_VERSION"),"panel":req["hardware"],"input":req["input"],"created":identity(),"preset":req["preset"]});
    let label = r["session"]["firmware_filename"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("Trace · {}", small(&txt(&r["firmware"]), 8)));
    let trace = dir.join("capture.dtrace");
    Ok(Reply::Report(
        Arc::new(Record {
            series,
            data: Arc::new(r),
            label,
            temp: Some(guard),
            trace: trace.is_file().then_some(trace),
        }),
        alt,
    ))
}
fn work(task: Work, cancel: &AtomicBool, notify: impl Fn(String)) -> Res<Reply> {
    match task {
        Work::Run(req, alt) => return execute(req, alt, cancel, notify),
        Work::ReplayPrefix(guard, firmware) => {
            let trace = guard.0.join("partial.dtrace");
            return execute(
                json!({"schema":1,"trace":trace,"expected":firmware,"sensitivity":false}),
                false,
                cancel,
                notify,
            );
        }
        Work::Load(p, alt) => {
            let mut r = bounded(&p, 16 << 20)?;
            validate(&r)?;
            let series = contract::read(&r)?;
            evidence::annotate(&mut r);
            let label = r["session"]["firmware_filename"]
                .as_str()
                .map(|x| format!("{} · saved", x))
                .unwrap_or_else(|| {
                    p.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string()
                });
            let t = p.with_file_name("capture.dtrace");
            let trace = (p.starts_with(root()) && t.is_file())
                .then(|| std::path::absolute(t))
                .transpose()?;
            return Ok(Reply::Report(
                Arc::new(Record {
                    series,
                    data: Arc::new(r),
                    label,
                    trace,
                    temp: None,
                }),
                alt,
            ));
        }
        Work::Profile(p) => {
            let v = bounded(&p, 8192)?;
            if v["schema"] != 1 || v["processor"] != "STM32H750xB" || !v["calibration"].is_null() {
                return Err("Unsupported profile".into());
            }
            return Ok(Reply::Profile(v));
        }
        Work::Write(p, v) => {
            write(&p, &v)?;
            return Ok(Reply::Done("Export saved".into()));
        }
        Work::Save(r, name, keep) => {
            if list()?.len() >= 12 {
                return Err("History full. Remove or export an entry first.".into());
            }
            let p = root().join(identity());
            fs::create_dir(&p)?;
            let mut tmp = Temp(p.clone());
            write(&p.join("report.json"), &r.data)?;
            if keep {
                let f = r.trace.as_ref().ok_or("No trace retained")?;
                if f.metadata()?.len() > 128 << 20 {
                    return Err("Trace exceeds retention limit".into());
                }
                fs::copy(f, p.join("capture.dtrace"))?;
            }
            write(
                &p.join("meta.json"),
                &json!({"name":name,"hash":r.data["firmware"],"trace":keep,"saved":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs()}),
            )?;
            tmp.0.clear();
        }
        Work::Rename(id, name) => {
            let p = stored(&id)?.join("meta.json");
            let mut m = bounded(&p, 16384)?;
            m["name"] = json!(name);
            fs::write(p, serde_json::to_vec(&m)?)?;
        }
        Work::Remove(id) => {
            let p = stored(&id)?;
            for k in ["capture.dtrace", "report.json", "meta.json"] {
                let f = p.join(k);
                if f.is_file() {
                    fs::remove_file(f)?
                }
            }
            fs::remove_dir(p)?;
        }
        Work::List => {}
    }
    Ok(Reply::Stored(list()?))
}
impl Analyzer {
    pub(super) fn start(&mut self, task: Work, ctx: &Context) {
        if self.flight.is_some() {
            return;
        }
        self.message.clear();
        self.storage = None;
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let c = stop.clone();
        let handle = thread::spawn(move || {
            let updates = std::cell::Cell::new(0);
            let r = work(task, &c, |s| {
                if updates.get() >= 64 {
                    return;
                }
                updates.set(updates.get() + 1);
                let _ = tx.send(Ok(Reply::Stage(s)));
                ctx.request_repaint();
            })
            .map_err(|e| e.to_string());
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        self.flight = Some(Flight {
            rx,
            stop,
            phase: "Preparing local analysis".into(),
            start: Instant::now(),
            handle: Some(handle),
        });
    }
    pub(super) fn cancel(&mut self) {
        if let Some(f) = &self.flight {
            f.stop.store(true, Ordering::Release)
        }
    }
    pub(crate) fn poll(&mut self, ctx: &Context) {
        while let Some(f) = &self.flight {
            let r = match f.rx.try_recv() {
                Ok(x) => x,
                Err(mpsc::TryRecvError::Empty) => {
                    // Phase changes and completion wake the UI immediately.
                    ctx.request_repaint_after(Duration::from_millis(333));
                    break;
                }
                _ => Err("Analysis worker disconnected".into()),
            };
            if let Ok(Reply::Stage(s)) = r {
                self.flight.as_mut().unwrap().phase = s;
                continue;
            }
            let stopped = f.stop.load(Ordering::Acquire);
            self.last_ms = f.start.elapsed().as_millis() as u64;
            self.flight = None;
            if stopped {
                distribution::mark("analysis-cancelled");
                self.message = "Analysis cancelled".into();
                break;
            }
            match r {
                Ok(Reply::Report(a, true)) if a.data["callback_focus"].is_number() => {
                    self.current = Some(a);
                    self.open(1, 3);
                    self.offset = 0;
                    self.ix = 0;
                }
                Ok(Reply::Report(a, true)) => {
                    self.other = Some(a);
                    self.ws.page = 5;
                    self.ws.pane = 1;
                    self.page = 4;
                    self.sub = 2;
                }
                Ok(Reply::Report(a, false)) => {
                    distribution::mark("analysis-complete");
                    self.profile = a.data["scenario"].clone();
                    self.name = a.label.clone();
                    self.trace_view = a.series.is_none();
                    if a.series.is_some() {
                        if let Some(i) = PRESETS
                            .iter()
                            .take(3)
                            .position(|name| a.data["desktop"]["preset"] == name.to_lowercase())
                        {
                            self.preset = i;
                        }
                    }
                    self.current = Some(a);
                    self.other = None;
                    self.page = 0;
                    self.reset();
                    self.drawer = 0;
                }
                Ok(Reply::Profile(v)) => self.profile = v,
                Ok(Reply::Done(s)) => {
                    if s == "Export saved" {
                        distribution::mark("report-exported");
                    }
                    self.message = s;
                }
                Err(s) => {
                    distribution::mark("analysis-error");
                    self.message = s;
                }
                Ok(Reply::Stage(_)) => unreachable!(),
                Ok(Reply::Storage(stop)) => self.storage = Some(stop),
                Ok(Reply::Stored(x)) => {
                    self.history = x;
                    self.drawer = 3;
                }
            }
        }
    }
}
impl Drop for Analyzer {
    fn drop(&mut self) {
        self.cancel();
        if let Some(mut f) = self.flight.take() {
            if let Some(h) = f.handle.take() {
                let _ = h.join();
            }
        }
        for r in [&mut self.current, &mut self.other].into_iter().flatten() {
            if let Some(x) = Arc::get_mut(r) {
                drop(x.temp.take())
            }
        }
    }
}

#[cfg(test)]
mod recovery {
    use super::*;

    fn prior() -> Arc<Record> {
        Arc::new(Record {
            series: None,
            data: Arc::new(
                json!({"timing_evidence":{"title":"Incomplete timing evidence", "unpriced_device_events":2063},"session":{"analyzed_utc":"2026-01-01T12:00:00Z"}}),
            ),
            label: "controls.elf".into(),
            trace: None,
            temp: None,
        })
    }
    #[test]
    fn cancelled_late_response_and_disconnect_cannot_replace_previous_report() {
        let ctx = Context::default();
        let mut a = Analyzer::standard();
        let kept = prior();
        a.current = Some(kept.clone());
        for attempt in 0..3 {
            let (tx, rx) = mpsc::channel();
            a.flight = Some(Flight {
                rx,
                stop: Arc::new(AtomicBool::new(false)),
                phase: "Preparing local analysis".into(),
                start: Instant::now(),
                handle: None,
            });
            if attempt != 1 {
                assert!(tx.send(Ok(Reply::Stage("observe".into()))).is_ok());
                assert!(tx.send(Ok(Reply::Report(prior(), false))).is_ok());
            }
            drop(tx);
            if attempt == 0 {
                a.cancel();
            }
            a.poll(&ctx);
            assert!(a.flight.is_none());
            assert_eq!(
                Arc::ptr_eq(&kept, a.current.as_ref().unwrap()),
                attempt != 2
            );
            if attempt == 0 {
                assert!(a.message.contains("cancelled"));
            }
            if attempt == 1 {
                assert!(a.message.contains("disconnected"));
            }
        }
    }
    #[test]
    fn bounded_recovery_is_explicit_and_keeps_report() {
        let mut analyzer = Analyzer::default();
        let kept = prior();
        analyzer.current = Some(kept.clone());
        let req = json!({"expected":"example","board":"seed3"});
        let mut status = json!({
            "code":"trace_storage", "phase":"capture", "complete":false,"state":"error",
            "observed_slots":485280, "drops":0, "budget_bytes":8388608,
            "retry":{"preset":"custom","ms":1,"ticks":30000,"callbacks":0,"budget":8}
        });
        analyzer.storage = StorageStop::from_status(&req, &status);
        assert_eq!(analyzer.storage.as_ref().unwrap().retry, Some((30000, 8)));
        assert!(analyzer.flight.is_none());
        analyzer.use_bounded();
        assert_eq!(
            (
                analyzer.preset,
                analyzer.custom_ms,
                analyzer.limit,
                analyzer.budget
            ),
            (3, 1, 30000, 8)
        );
        assert!(Arc::ptr_eq(&kept, analyzer.current.as_ref().unwrap()));
        assert!(analyzer.flight.is_none());
        status["retry"]["budget"] = json!(128);
        assert_eq!(StorageStop::from_status(&req, &status).unwrap().retry, None);
        status["complete"] = json!(true);
        assert!(StorageStop::from_status(&req, &status).is_none());
        analyzer.close_run();
        assert!(analyzer.current.is_none());
    }
    #[test]
    fn evidence_visible_at_small_width_and_with_open_inspectors() {
        let ctx = Context::default();
        let mut analyzer = Analyzer::default();
        let kept = prior();
        for width in [720., 1240.] {
            for drawer in 0..=3 {
                analyzer.drawer = drawer;
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 120.))),
                    ..Default::default()
                };
                let out = ctx.run(input, |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        assert!(!analyzer.status_ui(
                            ui,
                            Some(&kept),
                            "example",
                            "seed3",
                            true,
                            false
                        ));
                    });
                });
                let labels = out
                    .shapes
                    .iter()
                    .filter_map(|s| {
                        if let Shape::Text(t) = &s.shape {
                            assert!(s.clip_rect.contains_rect(t.visual_bounding_rect()));
                            Some(t.galley.text())
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                for required in [
                    "Incomplete timing evidence",
                    "2063 unpriced device requests",
                    "Hardware headroom unavailable",
                    "Evidence",
                ] {
                    assert!(labels.contains(required), "{labels}");
                }
                assert!(!labels.contains("99.6%"));
            }
        }
    }
}
