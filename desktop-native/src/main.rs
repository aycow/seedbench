#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use eframe::egui::*;
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
mod distribution;
mod model;
mod placement;
use model::*;
mod bridge;
use bridge::*;
mod design;
use design::*;
mod assets;
mod board;
use assets::Kit;
mod hardware;
mod routes;
use hardware::*;
mod app;
mod inspect;
mod monitor;
mod perf;
mod qa;
mod sound;
mod workbench;
use qa::Test;
use sound::Audio;
#[cfg(test)]
mod tests;
const TABS: [&str; 5] = ["Workbench", "Audio", "Performance", "Memory", "Debug"];
const DRAWERS: [&str; 4] = ["Console", "Diagnostics", "Oscilloscope", "Events"];
#[derive(Default)]
struct Bench {
    routes: routes::Cache,
    pan_mode: bool,
    canvas_press: Option<(Pos2, Vec2)>,
    wire_mode: bool,
    pinned: Option<usize>,
    dismiss: bool,
    anchor: Option<usize>,
    highlight: Option<usize>,
    rename: bool,
    clipboard: Option<Part>,
    moving_point: Option<usize>,
    key_sector: Option<usize>,
    selected: Vec<usize>,
    pending: Option<(usize, usize)>,
    edit: bool,
    library: bool,
    filter: String,
    pan: Vec2,
    zoom: f32,
    menu: Option<(Pos2, Instant, bool)>,
    pin: Option<usize>,
    wire: Option<(usize, usize)>,
    drag: Option<usize>,
    moving: bool,
    was_inspected: bool,
    entry: Option<usize>,
    held: Option<(usize, bool)>,
    release: Option<Instant>,
    mark: bool,
    hot: Option<usize>,
}
#[derive(Default)]
struct Preferences {
    expanded: bool,
    reduced: bool,
}
struct Studio {
    analysis: perf::Analyzer,
    local: distribution::Local,
    prefs: Preferences,
    bridge: Bridge,
    tex: Kit,
    project: Project,
    meta: Value,
    pins: Vec<Pin>,
    bench: Bench,
    audio: Audio,
    monitor: monitor::Monitor,
    undo: VecDeque<Project>,
    redo: Vec<Project>,
    tab: usize,
    drawer: usize,
    ready: bool,
    backend_ready: bool,
    source_intro: bool,
    first_frame: bool,
    software_device: Option<wgpu::Device>,
    #[cfg(windows)]
    placement: placement::Placement,
    restart: bool,
    busy: String,
    fault: String,
    retry_job: Option<&'static str>,
    live: bool,
    paused: bool,
    status: Value,
    stats: Value,
    mem: Value,
    profile: Value,
    messages: VecDeque<String>,
    events: VecDeque<String>,
    record: bool,
    replay: bool,
    offline: bool,
    dialog: String,
    path: String,
    last_status: Instant,
    last_tap: Instant,
    poll: bool,
    tap: bool,
    boot: f64,
    qa: Test,
    filter: String,
    bank: String,
    reg: String,
    artifact: String,
    clip: String,
    opened_at: Instant,
}
fn main() -> eframe::Result {
    distribution::mark("native-entry");
    let t = Instant::now();
    let args = std::env::args().collect::<Vec<_>>();
    if distribution::root().is_some() {
        let Some(data) = distribution::data() else {
            return Ok(());
        };
        std::fs::create_dir_all(data.join("out")).expect("Local app data unavailable");
        std::env::set_current_dir(data).unwrap();
    } else if let Some(root) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent()?.parent()?.parent().map(|r| r.to_owned()))
        .filter(|r| r.join("scripts/desktop_host.py").is_file())
    {
        let _ = std::env::set_current_dir(root);
    }
    if distribution::root().is_none() && !std::path::Path::new("scripts/desktop_host.py").is_file()
    {
        eprintln!("Start from a prepared checkout");
        return Ok(());
    }
    let shot = args
        .iter()
        .any(|s| matches!(s.as_str(), "--gallery" | "--perf-qa"));
    let icon = image::load_from_memory_with_format(
        include_bytes!("../../assets/branding/seedbench-icon.webp"),
        image::ImageFormat::WebP,
    )
    .expect("embedded SeedBench icon")
    .into_rgba8();
    let mut opts = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(IconData {
                width: icon.width(),
                height: icon.height(),
                rgba: icon.into_raw(),
            })
            .with_inner_size(if shot { [1440., 900.] } else { [800., 520.] })
            .with_min_inner_size([800., 520.])
            .with_clamp_size_to_monitor_size(true)
            .with_decorations(!shot),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    // Keep render-ahead surfaces bounded on integrated GPUs.
    if std::env::var_os("DAISY_DRIVER_DEFAULTS").is_none() {
        opts.wgpu_options.desired_maximum_frame_latency = Some(1);
        if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut opts.wgpu_options.wgpu_setup {
            let base = setup.device_descriptor.clone();
            setup.device_descriptor = std::sync::Arc::new(move |adapter| {
                let mut desc = base(adapter);
                desc.memory_hints = wgpu::MemoryHints::MemoryUsage;
                desc
            });
        }
    }
    let adapters = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let software = args.iter().any(|s| s == "--software");
    let requested = if software {
        wgpu::Backends::DX12
    } else {
        wgpu::Backends::from_env().unwrap_or(wgpu::Backends::DX12 | wgpu::Backends::VULKAN)
    };
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut opts.wgpu_options.wgpu_setup {
        setup.instance_descriptor.backends = requested;
        let seen = adapters.clone();
        setup.native_adapter_selector = Some(std::sync::Arc::new(move |devices, surface| {
            let mut names = Vec::new();
            let choice = devices
                .iter()
                .filter(|a| {
                    let info = a.get_info();
                    names.push(format!(
                        "{} ({:?}, {:?})",
                        info.name, info.backend, info.device_type
                    ));
                    (!software || info.device_type == wgpu::DeviceType::Cpu)
                        && surface.is_none_or(|s| a.is_surface_supported(s))
                })
                .min_by_key(|a| {
                    let info = a.get_info();
                    (
                        info.device_type == wgpu::DeviceType::Cpu,
                        info.backend != wgpu::Backend::Dx12,
                    )
                });
            *seen.lock().unwrap() = names.join(", ");
            choice
                .cloned()
                .ok_or_else(|| "No compatible display surface and adapter".to_owned())
        }));
    }
    let result = eframe::run_native(
        "SeedBench",
        opts,
        Box::new(move |cc| {
            distribution::mark("graphics-ready");
            let ctx = &cc.egui_ctx;
            theme(ctx);
            let gpu = cc
                .wgpu_render_state
                .as_ref()
                .map(|s| s.adapter.get_info())
                .unwrap();
            distribution::mark(&format!("adapter-{:?}-{}", gpu.backend, gpu.name));
            let qa = Test::new(
                &args,
                t,
                format!("{} · {:?} · {}", gpu.name, gpu.backend, gpu.driver),
            );
            let mut a = Studio {
                analysis: perf::Analyzer::standard(),
                local: distribution::Local::read(),
                prefs: Default::default(),
                bridge: Bridge::new(ctx.clone()),
                tex: Kit::new(ctx),
                project: Default::default(),
                meta: Value::Null,
                pins: vec![],
                bench: Bench {
                    zoom: 1.,
                    ..Default::default()
                },
                audio: Default::default(),
                monitor: Default::default(),
                undo: VecDeque::new(),
                redo: vec![],
                tab: 0,
                drawer: 0,
                ready: false,
                backend_ready: false,
                source_intro: args.iter().any(|s| s == "--welcome"),
                first_frame: true,
                software_device: cc
                    .wgpu_render_state
                    .as_ref()
                    .filter(|_| {
                        gpu.backend == wgpu::Backend::Dx12
                            && gpu.device_type == wgpu::DeviceType::Cpu
                    })
                    .map(|s| s.device.clone()),
                #[cfg(windows)]
                placement: Default::default(),
                restart: false,
                busy: String::new(),
                fault: String::new(),
                retry_job: None,
                live: false,
                paused: false,
                status: Value::Null,
                stats: Value::Null,
                mem: Value::Null,
                profile: Value::Null,
                messages: VecDeque::new(),
                events: VecDeque::new(),
                record: false,
                replay: false,
                offline: false,
                dialog: String::new(),
                path: String::new(),
                last_status: t,
                last_tap: t,
                poll: false,
                tap: false,
                boot: 0.,
                qa,
                filter: String::new(),
                bank: "FLASH".into(),
                reg: "sai".into(),
                artifact: String::new(),
                clip: String::new(),
                opened_at: t,
            };
            a.prefs.reduced = a.local.reduced;
            if a.prefs.reduced {
                ctx.style_mut(|st| st.animation_time = 0.);
            }
            distribution::mark("assets-initialized");
            if let Some(root) = distribution::root().filter(|_| a.qa.mode.is_empty()) {
                if let Ok(bytes) = std::fs::read(root.join("resources/board.json")) {
                    if let Ok(meta) = serde_json::from_slice::<Value>(&bytes) {
                        a.meta = meta;
                        a.pins = board_pins(true, &a.meta);
                        a.artifact = a.project.firmware.clone();
                        a.clip = a.project.audio.clone();
                        distribution::mark("editor-ready");
                    }
                }
            }
            if a.meta.is_null() {
                a.job(json!({"op":"info"}));
            } else {
                // FIFO handshake. No project is loaded or replaced by this reply.
                a.bridge.send(json!({"op":"info"}));
                if a.local.welcomed {
                    a.job(json!({"op":"image","firmware":a.artifact}));
                }
            }
            Ok(Box::new(a))
        }),
    );
    if let Err(err) = &result {
        let names = adapters.lock().unwrap();
        let msg = format!("Display initialization failed. Adapters: {}. Requested: {requested:?}. {err}\nUpdate the display driver or VM graphics drivers and try a local Direct3D 12 or Vulkan session. Try SeedBench.exe --software for DX12 software rendering if supported. This occurs before the emulation worker starts.", if names.is_empty() {"none reported"} else {&names});
        eprintln!("{msg}");
        if let Some(path) = distribution::data() {
            let _ = std::fs::write(path.join("graphics-error.log"), &msg);
            #[cfg(windows)]
            if std::env::var_os("DAISY_STARTUP_TRACE").is_none() {
                let wide: Vec<_> = msg.encode_utf16().chain([0]).collect();
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
                        std::ptr::null_mut(),
                        wide.as_ptr(),
                        std::ptr::null(),
                        16,
                    );
                }
            }
        }
    }
    result
}
