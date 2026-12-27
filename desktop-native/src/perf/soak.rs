//! Explicit QA only. Drive the same command path as --perf-qa, repeating
//! complete project round trips until the requested elapsed time has passed.
use super::*;
pub(super) struct Soak {
    pub seconds: u64,
    pub cycle: usize,
    pub root: PathBuf,
    started: Instant,
    draws: u64,
    max_gap: u64,
    last_draw: Instant,
    samples: [u64; 501],
    startup: Value,
}
impl Soak {
    pub fn new() -> Self {
        let seconds = std::env::args()
            .nth(2)
            .and_then(|s| s.parse().ok())
            .unwrap_or(3600)
            .clamp(1, 86400);
        let root = std::env::current_dir().unwrap().join(format!(
            "out/m30-soak-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs()
        ));
        std::fs::create_dir_all(&root).expect("QA output path");
        Self {
            seconds,
            root,
            cycle: 0,
            started: Instant::now(),
            draws: 0,
            max_gap: 0,
            last_draw: Instant::now(),
            samples: [0; 501],
            startup: Value::Null,
        }
    }
    pub fn commands(&mut self) -> Vec<Value> {
        let i = self.cycle;
        let controls = i % 2 == 1;
        let images = std::env::var_os("SEEDBENCH_M31_QA_IMAGES").map(PathBuf::from);
        let mut firmware = if let Some(path) = images {
            json!({"op":"load","panel":controls,"frames":if i%3==2 {512} else {2048},"blocks":if i%3==2 {4} else {8},"path":path.join(if controls {"Panel.elf"} else {"Stereo.elf"})})
        } else {
            json!({"op":"fw","name":if controls{"controls"}else{"passthrough"}})
        };
        if let Some(dir) = std::env::var_os("SEEDBENCH_M32_QA_WAV") {
            // Alternate two real PCM fixtures with the existing demonstration input.
            if i % 3 != 0 {
                firmware["clip"] = json!(PathBuf::from(dir).join(if i % 3 == 1 {
                    "reed.wav"
                } else {
                    "pulse.wav"
                }));
            }
        }
        let path = self.root.join(format!("sample-{i}.daisy"));
        let mut commands = vec![
            json!({"op":"ready"}),
            json!({"op":"close-report"}),
            firmware,
            json!({"op":"wait","s":0.4}),
            json!({"op":"resize","w":if controls{1024}else{1600},"h":if controls{768}else{900},"dpi":1}),
            json!({"op":"live"}),
            json!({"op":"wait","s":2}),
        ];
        if i == 0 && self.seconds >= 3600 {
            for tick in 0..120 {
                commands.push(json!({"op":"delay","s":5}));
                if tick % 10 == 0 {
                    commands.push(json!({"op":"view","tab":(tick/10)%2}));
                }
            }
        }
        if i % 6 == 3 {
            commands.push(json!({"op":"pause-preview"}));
            commands.push(json!({"op":"wait","s":0.45}));
            commands.push(json!({"op":"pause-preview"}));
            commands.push(json!({"op":"wait","s":0.35}));
        }
        if controls {
            commands.push(json!({"op":"control","value":if i%4==1{0.76}else{0.21}}));
            commands.push(json!({"op":"delay","s":1}));
            commands.push(json!({"op":"bypass","value":true}));
            commands.push(json!({"op":"delay","s":1}));
            commands.push(json!({"op":"bypass","value":false}));
            commands.push(json!({"op":"encoder","value":if i%4==1 {1} else {-1}}));
            commands.push(json!({"op":"delay","s":0.6}));
        }
        commands.extend([
            json!({"op":"view","tab":1}),
            json!({"op":"delay","s":2}),
            json!({"op":"live"}),
            json!({"op":"wait","s":0.4}),
            json!({"op":"save-project","id":i}),
            json!({"op":"wait","s":0.2}),
            json!({"op":"project","path":path}),
            json!({"op":"wait","s":0.4}),
            json!({"op":"view","tab":1}),
            json!({"op":"render"}),
            json!({"op":"wait","s":1}),
            json!({"op":"view","tab":3}),
            json!({"op":"delay","s":1}),
            json!({"op":"view","tab":4}),
            json!({"op":"delay","s":1}),
            json!({"op":"capture","preset":1}),
            json!({"op":"delay","s":1.2}),
            json!({"op":"cancel"}),
            json!({"op":"wait","s":0.}),
            json!({"op":"capture","preset":if i%5==3{2}else if i%3==2{1}else{0}}),
            json!({"op":"view","tab":0}),
            json!({"op":"delay","s":2}),
            json!({"op":"view","tab":2}),
            json!({"op":"wait","s":0.5}),
            json!({"op":"delay","s":2}),
            json!({"op":"view","page":1,"selected":9}),
            json!({"op":"delay","s":1}),
            json!({"op":"peak"}),
            json!({"op":"delay","s":1}),
            json!({"op":"view","page":2,"ix":1}),
            json!({"op":"delay","s":1}),
            json!({"op":"view","page":3,"ix":5}),
            json!({"op":"stress","s":3}),
            json!({"op":"view","page":4}),
            json!({"op":"delay","s":1}),
            json!({"op":"view","page":5}),
            json!({"op":"delay","s":1}),
            json!({"op":"export-summary","id":i}),
            json!({"op":"wait","s":0.3}),
            json!({"op":"close-report"}),
        ]);
        commands
    }
    pub fn draw(&mut self, t: Instant) {
        self.draws += 1;
        self.max_gap = self
            .max_gap
            .max(t.saturating_duration_since(self.last_draw).as_millis() as u64);
        self.last_draw = t;
        self.samples[(t.elapsed().as_micros() / 100).min(500) as usize] += 1;
    }
    pub fn save(&mut self, step: usize, studio: &Studio, done: bool) {
        if self.startup.is_null() && studio.ready {
            self.startup = json!(studio.opened_at.elapsed().as_millis())
        }
        let percentile = |pct: u64| {
            let mut n = 0u64;
            self.samples
                .iter()
                .position(|v| {
                    n += v;
                    n * 100 >= pct * self.draws
                })
                .unwrap_or(500) as f64
                / 10.
        };
        let summary = json!({"root":self.root,"target_s":self.seconds,"elapsed_s":self.started.elapsed().as_secs_f64(),"cycle":self.cycle,"step":step,"done":done,"draws":self.draws,"max_draw_gap_ms":self.max_gap,"ui_ms_capped_at_50":[percentile(50),percentile(95),percentile(99)],"ready_ms":self.startup,"gpu":studio.qa.gpu(),"pid":std::process::id()});
        let _ = std::fs::write("out/native-m30-soak.json", summary.to_string());
        let _ = std::fs::write(self.root.join("summary.json"), summary.to_string());
    }
}
