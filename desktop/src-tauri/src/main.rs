#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use serde_json::Value;
use std::{
    env,
    io::{BufRead, BufReader, Read, Write},
    process::{Child, ChildStdout, Command, Stdio},
    sync::{Arc, Mutex},
};

struct Bridge {
    child: Child,
    output: BufReader<ChildStdout>,
}

impl Bridge {
    fn launch() -> Result<Self, String> {
        let exe = env::current_exe().map_err(|e| e.to_string())?;
        let root = exe
            .ancestors()
            .find(|p| p.join("scripts/desktop_host.py").is_file())
            .ok_or("Place SeedBench inside its prepared checkout, for example in out/")?;
        let program = env::var_os("DAISY_PYTHON").unwrap_or_else(|| {
            if cfg!(windows) {
                "python".into()
            } else {
                "python3".into()
            }
        });
        let mut cmd = Command::new(program);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut child = cmd
            .current_dir(root)
            .args(["-u", "-X", "utf8", "scripts/desktop_host.py"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("Cannot start Python host: {e}"))?;
        let output = BufReader::new(child.stdout.take().unwrap());
        Ok(Self { child, output })
    }

    fn send(&mut self, request: Value) -> std::io::Result<()> {
        let pipe = self.child.stdin.as_mut().unwrap();
        serde_json::to_writer(&mut *pipe, &request)?;
        pipe.write_all(b"\n")?;
        pipe.flush()
    }

    fn samples(&mut self, lane: String) -> std::io::Result<tauri::ipc::Response> {
        self.send(serde_json::json!({"op":"samples", "lane":lane}))?;
        let mut len = [0; 4];
        self.output.read_exact(&mut len)?;
        let size = u32::from_le_bytes(len) as usize;
        if size > 11 * 48000 * 4 || size % 4 != 0 {
            return Err(std::io::Error::other("Invalid stereo buffer length"));
        }
        let mut data = vec![0; size];
        self.output.read_exact(&mut data)?;
        Ok(tauri::ipc::Response::new(data))
    }

    fn exchange(&mut self, request: Value) -> std::io::Result<Value> {
        self.send(request)?;
        let mut line = String::new();
        if self.output.read_line(&mut line)? == 0 {
            return Err(std::io::Error::other(
                "Python exited. Check Python and backend installation.",
            ));
        }
        Ok(serde_json::from_str(&line)?)
    }
}
impl Drop for Bridge {
    fn drop(&mut self) {
        // EOF runs Python's finally block, including the muted device shutdown.
        self.child.stdin.take();
        let _ = self.child.wait();
    }
}

type Host = Arc<Mutex<Option<Bridge>>>;

async fn dispatch<T: Send + 'static>(
    host: tauri::State<'_, Host>,
    action: impl FnOnce(&mut Bridge) -> std::io::Result<T> + Send + 'static,
) -> Result<T, String> {
    let host = Arc::clone(host.inner());
    tauri::async_runtime::spawn_blocking(move || {
        let mut slot = host.lock().map_err(|_| "Host lock failed")?;
        if slot.is_none() {
            *slot = Some(Bridge::launch()?);
        }
        match action(slot.as_mut().unwrap()) {
            Ok(v) => Ok(v),
            Err(e) => {
                *slot = None;
                Err(e.to_string())
            }
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn request(
    window: tauri::Window,
    host: tauri::State<'_, Host>,
    payload: Value,
) -> Result<Value, String> {
    if payload["op"] == "samples" {
        return Err("Use the binary samples command".into());
    }
    let compact = payload["compact"] == true;
    let mut reply = dispatch(host, move |bridge| bridge.exchange(payload)).await?;
    if compact && reply["result"].is_object() {
        reply["result"]["minimized"] = Value::Bool(window.is_minimized().unwrap_or(false));
    }
    Ok(reply)
}

#[tauri::command]
async fn samples(
    host: tauri::State<'_, Host>,
    lane: String,
) -> Result<tauri::ipc::Response, String> {
    dispatch(host, move |bridge| bridge.samples(lane)).await
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Host::default())
        .invoke_handler(tauri::generate_handler![request, samples])
        .run(tauri::generate_context!())
        .expect("SeedBench application");
}
