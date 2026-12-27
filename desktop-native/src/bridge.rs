//! The controller remains the sole owner of Renode, the file clock and DSP path.
use super::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Command, Stdio},
    sync::mpsc::{sync_channel, Receiver, SyncSender},
    thread::{self, JoinHandle},
};
#[derive(Default)]
pub struct Reply {
    pub op: String,
    pub data: Value,
    pub audio: Vec<[f32; 2]>,
    pub error: String,
    pub ms: f64,
}
pub struct Bridge {
    #[cfg(windows)]
    job: std::sync::Arc<std::sync::Mutex<Option<distribution::Job>>>,
    tx: Option<SyncSender<Value>>,
    rx: Option<Receiver<Reply>>,
    worker: Option<JoinHandle<()>>,
}
impl Bridge {
    pub fn new(ctx: Context) -> Self {
        let (tx, commands) = sync_channel::<Value>(32);
        let (answer, rx) = sync_channel(8);
        #[cfg(windows)]
        let job = std::sync::Arc::new(std::sync::Mutex::new(None));
        #[cfg(windows)]
        let control = job.clone();
        let worker = thread::spawn(move || {
            let post = |r| {
                let ok = answer.send(r).is_ok();
                ctx.request_repaint();
                ok
            };
            let mut cmd = if let Some(root) = distribution::root() {
                let mut c = Command::new(root.join("runtime/python/python.exe"));
                c.env("DAISY_FRONTEND_PID", std::process::id().to_string());
                c.args(["-I", "-B", "-X", "utf8", "-u"])
                    .arg(root.join("runtime/launch.py"))
                    .current_dir(&root);
                c
            } else {
                let mut c = Command::new(if cfg!(windows) { "python" } else { "python3" });
                c.args(["-u", "scripts/desktop_host.py"]);
                c
            };
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            let child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn();
            let mut child = match child {
                Ok(p) => p,
                Err(e) => {
                    post(Reply {
                        op: "fatal".into(),
                        error: format!("Backend process creation failed ({e}). Check the Python runtime and its permissions."),
                        ..Default::default()
                    });
                    return;
                }
            };
            #[cfg(windows)]
            let _job = match distribution::Job::own(&child) {
                Ok(j) => j,
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    post(Reply {
                        op: "fatal".into(),
                        error: format!("Could not supervise backend: {e}"),
                        ..Default::default()
                    });
                    return;
                }
            };
            #[cfg(windows)]
            {
                *control.lock().unwrap() = Some(_job);
            }
            distribution::mark("worker-created");
            let mut input = child.stdin.take().unwrap();
            let mut output = BufReader::with_capacity(512 * 1024, child.stdout.take().unwrap());
            let mut raw = vec![];
            loop {
                let req = match commands.recv_timeout(Duration::from_millis(750)) {
                    Ok(req) => req,
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(_) => {
                        if child.try_wait().ok().flatten().is_some() {
                            post(Reply {
                                op: "fatal".into(),
                                error: "Desktop backend exited unexpectedly".into(),
                                ..Default::default()
                            });
                            break;
                        }
                        continue;
                    }
                };
                let op = req["op"].as_str().unwrap_or("").to_owned();
                let t = Instant::now();
                let mut reply = Reply {
                    op: op.clone(),
                    ..Default::default()
                };
                let work = || -> std::io::Result<()> {
                    writeln!(input, "{req}")?;
                    input.flush()?;
                    let lane = match op.as_str() {
                        "samples" => Some("scope"),
                        _ => {
                            let mut s = String::new();
                            output.by_ref().take(32 << 20).read_line(&mut s)?;
                            let mut v: Value = serde_json::from_str(&s)?;
                            if let Some(e) = v["error"].as_str() {
                                reply.error = e.into();
                                return Ok(());
                            }
                            reply.data = v["result"].take();
                            match op.as_str() {
                                "audio" => Some("input"),
                                "render" => Some("output"),
                                "stop" if reply.data["take_frames"].as_u64().unwrap_or(0) > 0 => {
                                    Some("output")
                                }
                                _ => None,
                            }
                        }
                    };
                    if let Some(lane) = lane {
                        if lane != "scope" {
                            writeln!(input, "{}", json!({"op":"samples","lane":lane}))?;
                            input.flush()?;
                        }
                        let mut n = [0u8; 4];
                        output.read_exact(&mut n)?;
                        let n = u32::from_le_bytes(n) as usize;
                        if n > 121 * 48000 * 4 || n % 4 != 0 {
                            return Err(std::io::Error::other("Invalid PCM packet"));
                        }
                        raw.resize(n, 0);
                        output.read_exact(&mut raw)?;
                        reply.audio = raw
                            .chunks_exact(4)
                            .map(|s| {
                                [
                                    i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.,
                                    i16::from_le_bytes([s[2], s[3]]) as f32 / 32768.,
                                ]
                            })
                            .collect();
                    }
                    Ok(())
                };
                if let Err(e) = {
                    let mut work = work;
                    work()
                } {
                    post(Reply {
                        op: "fatal".into(),
                        error: format!("Backend process creation failed ({e}). Check the Python runtime and its permissions."),
                        ..Default::default()
                    });
                    break;
                }
                reply.ms = t.elapsed().as_secs_f64() * 1000.;
                if !post(reply) {
                    break;
                }
            }
            drop(input);
            drop(output);
            let _ = child.wait();
        });
        Self {
            tx: Some(tx),
            rx: Some(rx),
            worker: Some(worker),
            #[cfg(windows)]
            job,
        }
    }
    pub fn send(&self, v: Value) -> bool {
        self.tx.as_ref().unwrap().try_send(v).is_ok()
    }
    pub fn poll(&self) -> Option<Reply> {
        self.rx.as_ref()?.try_recv().ok()
    }
}
impl Drop for Bridge {
    fn drop(&mut self) {
        drop(self.rx.take());
        drop(self.tx.take());
        if let Some(h) = self.worker.take() {
            // A blocked pipe must never hold application shutdown hostage.
            let end = Instant::now() + Duration::from_secs(3);
            while !h.is_finished() && Instant::now() < end {
                thread::sleep(Duration::from_millis(10));
            }
            // Close only our backend job. A blocked pipe then unwinds even when
            // Renode or an in-flight request could not stop cooperatively.
            #[cfg(windows)]
            {
                self.job.lock().unwrap().take();
            }
            if h.is_finished() {
                let _ = h.join();
            }
            #[cfg(windows)]
            if let Some(root) = distribution::root() {
                use std::os::windows::process::CommandExt;
                // Run the marker/lease check after handles have been released. A
                // different running frontend has a separate job and PID prefix.
                if let Ok(mut cleanup) = Command::new(root.join("runtime/python/python.exe"))
                    .args(["-I", "-B", "-X", "utf8"])
                    .arg(root.join("runtime/launch.py"))
                    .arg("--reap-backend")
                    .env("DAISY_FRONTEND_PID", std::process::id().to_string())
                    .creation_flags(0x08000000)
                    .current_dir(&root)
                    .spawn()
                {
                    let end = Instant::now() + Duration::from_secs(7);
                    while matches!(cleanup.try_wait(), Ok(None)) {
                        if Instant::now() >= end {
                            let _ = cleanup.kill();
                            let _ = cleanup.wait();
                            break;
                        }
                        thread::sleep(Duration::from_millis(20));
                    }
                }
                if let Some(dir) = distribution::data() {
                    let _ =
                        std::fs::remove_file(dir.join(format!("cancel-{}", std::process::id())));
                }
            }
        }
    }
}
