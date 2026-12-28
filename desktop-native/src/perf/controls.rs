use super::*;
impl Workspace {
    fn settings(&mut self, ui: &mut Ui, preset: &mut usize) {
        title(ui, "Analysis settings");
        tabs(ui, preset, &PRESETS);
        let explanation=[
            "256 callbacks   /   6 samples   /   32 MiB   ·   Short window with limited coverage",
            "2,400 callbacks   /   12 samples   /   64 MiB   ·   Recommended for state-aware screening",
            "10,000 callbacks   /   28 samples   /   96 MiB   ·   Extended search for rare paths",
            "Observation ends at the first limit. Fewer detailed samples can leave states unresolved.",
        ][*preset];
        ui.label(explanation);
        if *preset == 3 {
            ui.add_space(4.);
            ui.horizontal_wrapped(|ui| {
                for (name, field, max) in [
                    ("Callbacks", &mut self.observe, 30000),
                    ("Duration (ms)", &mut self.duration, 60000),
                    ("Detailed samples", &mut self.samples, 64),
                    ("Trace (MiB)", &mut self.budget, 128),
                ] {
                    ui.label(name);
                    ui.add(DragValue::new(field).range(1..=max));
                }
            });
            self.samples = self.samples.min(self.observe);
            ui.horizontal_wrapped(|ui| {
                ui.label("Scope");
                choose(ui, "scope", &mut self.scope, &["Callback", "Service"]);
                ui.label("Sampling seed");
                ui.add(DragValue::new(&mut self.seed).range(0..=u32::MAX));
                ui.checkbox(&mut self.startup, "Include startup");
            });
            if self.scope == 1 {
                ui.colored_label(GOLD,"Service estimates include conversion and interrupt software. Event latency and hardware return are excluded.");
            }
            if self.budget < 8 || self.observe > 10000 || self.samples > 28 {
                ui.colored_label(GOLD,"Resource limits may end this capture early. Start with Standard if the trace fills up.");
            }
        }
        section(ui, "Hardware profile");
        ui.label("Seed3 internal   ·   400 MHz   ·   Experimental estimate");
        hint(
            ui,
            "The Workbench board determines the profile. External SDRAM remains uncalibrated.",
        );
        hint(ui,"A separate boot uses the current wiring and audio source. Previous gestures and audio position are not replayed. You may switch workspaces during analysis.");
    }
}
use workspace::Workspace;

impl Analyzer {
    pub(super) fn configure(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.ws.legacy, false, "State-aware analysis");
            ui.selectable_value(&mut self.ws.legacy, true, "Original trace capture");
        });
        ui.separator();
        if self.ws.legacy {
            self.capture_ui(ui)
        } else {
            self.ws.settings(ui, &mut self.preset)
        }
    }
    pub(super) fn extend_request(&self, req: &mut Value) {
        let w = &self.ws;
        req["m30"] = json!(true);
        req["hardware_profile"] = json!("seed3");
        if self.preset == 3 {
            req["observe"] = json!(w.observe);
            req["duration_ms"] = json!(w.duration);
            req["samples"] = json!(w.samples);
            req["seed"] = json!(w.seed);
            req["startup"] = json!(w.startup);
            req["scope"] = json!(if w.scope == 1 { "service" } else { "callback" });
            req["budget"] = json!(w.budget);
        }
    }
}
pub(super) fn phase(s: &str) -> &str {
    match s {
        "prepare" | "Preparing local analysis" => "Preparing firmware",
        "observe" | "observation" => "Observing callbacks",
        "states" | "select" | "sampling" => "Identifying execution states",
        "capture" | "representatives" | "recapture" => "Capturing representative paths",
        "decode" | "analyze" => "Analyzing instructions",
        "model" | "timing" | "estimate" => "Estimating hardware timing",
        "save" | "report" | "reconstruct" => "Generating report",
        _ => s,
    }
}
pub(super) fn empty(ui: &mut Ui, busy: bool, legacy: bool) {
    ui.add_space((ui.available_height() * 0.13).clamp(8., 120.));
    ui.vertical_centered(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(180., 122.), Sense::hover());
        let p = ui.painter_at(r);
        let c = r.center() + vec2(0., 8.);
        for i in 0..=32 {
            let angle = Vec2::angled(std::f32::consts::PI * (0.8 + 1.4 * i as f32 / 32.));
            line(
                &p,
                c + angle * 49.,
                c + angle * if i % 4 == 0 { 59. } else { 53. },
                1.5,
                if i % 4 == 0 { DIM } else { STRONG },
            );
        }
        glyph(&p, c, 3, TEAL);
        ui.heading(if busy {
            "Analyzing a separate execution"
        } else {
            "Explore your firmware’s processing demand"
        });
        hint(
            ui,
            if busy {
                "Switch workspaces while the analyzer runs, or press Escape to cancel."
            } else if legacy {
                "Original trace capture   ·   Hardware headroom unavailable"
            } else {
                "Analyze Performance boots a fresh board for the selected audio scope."
            },
        );
        if !busy && !legacy {
            hint(
                ui,
                "Seed3 internal   ·   400 MHz   ·   Experimental offline calibration",
            );
        }
    });
}
