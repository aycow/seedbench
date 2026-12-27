//! Per-session only. No device IDs, consent or live samples in saved projects.
use super::*;

pub struct Monitor {
    pub live_input: bool,
    pub api: &'static str,
    pub period: u32,
    pub transfer: u32,
    pub target: u32,
    pub preset: &'static str,
    pub setup: bool,
    pub devices: Vec<Value>,
    pub output: String,
    pub input: String,
    pub route: &'static str,
    pub out_route: &'static str,
    pub level: f32,
    pub trim: f32,
    pub dry: f32,
    pub protect: bool,
    pub policy: &'static str,
    pub looping: bool,
    pub armed: bool,
    pub take: bool,
    pub stopping: bool,
    pub hardware: bool,
    pub offset: u64,
    pub scanned: bool,
}
impl Default for Monitor {
    fn default() -> Self {
        Self {
            live_input: false,
            api: "shared",
            period: 0,
            transfer: 256,
            target: 1440,
            preset: "Maximum stability",
            setup: false,
            devices: Vec::new(),
            output: String::new(),
            input: String::new(),
            route: "right",
            out_route: "stereo",
            level: 0.05,
            trim: 1.,
            dry: 0.,
            protect: true,
            policy: "safe",
            looping: true,
            armed: false,
            take: false,
            stopping: false,
            hardware: false,
            offset: 0,
            scanned: false,
        }
    }
}
impl Monitor {
    fn name(&self, id: &str) -> String {
        self.devices
            .iter()
            .find(|s| s["id"] == id)
            .map_or_else(|| "Choose device".to_owned(), |v| txt(&v["name"]))
    }
    fn available(&self, id: &str, field: &str) -> bool {
        !id.is_empty()
            && self
                .devices
                .iter()
                .any(|v| v["id"] == id && num(&v[field]) > 0.)
    }
    fn valid(&self) -> bool {
        self.available(&self.output, "outputs")
            && (!self.live_input || self.available(&self.input, "inputs"))
    }
    fn request(&self) -> Value {
        json!({"consent":true,"output_id":self.output,"input_id":self.live_input.then_some(&self.input),"routing":self.route,"out_route":self.out_route,"gain":self.trim,"volume":self.level,"dry":self.dry,"protect":self.protect})
    }
    fn endpoint(&mut self, ui: &mut Ui, input: bool) {
        let field = if input { "inputs" } else { "outputs" };
        let label = if input { "Input" } else { "Output" };
        let id = if input { &self.input } else { &self.output };
        let mut selected = id.clone();
        let label_text = self.name(id);
        ui.horizontal(|ui| {
            ui.add_sized([62., 23.], Label::new(label));
            ComboBox::from_id_salt(field)
                .width((ui.available_width() - 140.).max(112.))
                .truncate()
                .selected_text(label_text)
                .show_ui(ui, |ui| {
                    for d in self.devices.iter().filter(|d| num(&d[field]) > 0.) {
                        ui.selectable_value(
                            &mut selected,
                            txt(&d["id"]),
                            format!(
                                "{}  ·  {} ch  ·  {} Hz",
                                txt(&d["name"]),
                                txt(&d[field]),
                                txt(&d["default_rate"])
                            ),
                        );
                    }
                });
            let route = if input {
                &mut self.route
            } else {
                &mut self.out_route
            };
            let labels = if input {
                ["Stereo", "1 · Left", "2 · Right", "Sum", "Swap"]
            } else {
                ["Stereo", "Left only", "Right only", "Mono", "Swap"]
            };
            let values = ["stereo", "left", "right", "mono", "swap"];
            ComboBox::from_id_salt((field, 1))
                .width(104.)
                .selected_text(labels[values.iter().position(|v| v == route).unwrap_or(0)])
                .show_ui(ui, |ui| {
                    for (value, label) in values.into_iter().zip(labels) {
                        ui.selectable_value(route, value, label);
                    }
                });
        });
        if let Some(device) = self
            .devices
            .iter()
            .find(|v| v["id"] == selected && num(&v["default_rate"]) != 48000.)
        {
            ui.colored_label(
                GOLD,
                format!(
                    "{label} defaults to {} Hz. Shared mode may convert to or from 48 kHz.",
                    txt(&device["default_rate"])
                ),
            );
        }
        if input {
            self.input = selected
        } else {
            self.output = selected
        }
    }
}
impl Studio {
    pub(crate) fn prepare_audio(&mut self, req: &mut Value) -> bool {
        let consent = std::mem::take(&mut self.monitor.armed);
        if self.monitor.live_input && !consent {
            self.tab = 1;
            self.monitor.setup = true;
            return false;
        }
        self.monitor.hardware = false;
        if consent {
            if !self.monitor.valid() {
                self.warn("Select the audio endpoints again.");
                return false;
            }
            req["monitor"] = self.monitor.request();
            if self.monitor.live_input && self.monitor.api != "reference" {
                req["monitor"]["api"] = json!(self.monitor.api);
                req["monitor"]["period"] = json!(self.monitor.period);
                req["monitor"]["target_frames"] = json!(self.monitor.target);
                req["frames"] = json!(self.monitor.transfer);
                req["blocks"] =
                    json!((self.monitor.target.div_ceil(self.monitor.transfer)).clamp(1, 16));
            }
            if std::mem::take(&mut self.monitor.take) && self.monitor.live_input {
                req["take_consent"] = json!(true);
                self.audio.out = Default::default();
            }
            req["record"] = json!(false);
            self.monitor.hardware = true;
        }
        let manual = self.monitor.policy == "manual";
        req["policy"] = json!(if manual || self.monitor.live_input {
            "manual"
        } else {
            self.monitor.policy
        });
        req["loop"] = json!(self.monitor.looping);
        req["offset"] = json!(if self.monitor.live_input {
            0
        } else {
            self.monitor.offset
        });
        true
    }
    pub(crate) fn mode_select(&mut self, ui: &mut Ui) {
        let mode = if self.offline {
            0
        } else if self.monitor.live_input {
            2
        } else {
            1
        };
        let labels = ["Offline", "Buffered", "Live input"];
        let mut next = mode;
        ComboBox::from_id_salt("mode")
            .width(94.)
            .selected_text(labels[mode])
            .show_ui(ui, |ui| {
                for (i, t) in [
                    "Offline render · WAV",
                    "Buffered preview · file",
                    "Live audio · instrument",
                ]
                .into_iter()
                .enumerate()
                {
                    ui.selectable_value(&mut next, i, t);
                }
            });
        if mode != next {
            self.offline = next == 0;
            self.monitor.live_input = next == 2;
            self.monitor.take = false;
            self.monitor.armed = false;
            if next == 2 {
                self.tab = 1;
                self.monitor.setup = true;
            }
        }
    }
    pub(crate) fn toggle_mute(&mut self) {
        if self.live && self.monitor.hardware && !self.monitor.stopping {
            let currently_muted = self.status["monitor"]["monitor_muted"] != false;
            if !self
                .bridge
                .send(json!({"op":"mute","muted":!currently_muted}))
            {
                self.monitor_stop();
                self.warn("Audio command queue full. Stopping session.")
            }
        }
    }
    pub(crate) fn monitor_stop(&mut self) {
        self.restart = false;
        if self.live {
            self.monitor.stopping = true;
            if self.monitor.hardware {
                self.bridge.send(json!({"op":"mute","muted":true}));
            }
            self.job(json!({"op":"stop"}));
        }
    }
    pub(crate) fn audio_strip(&mut self, ui: &mut Ui) {
        let device = self.live && self.monitor.hardware;
        let silent = !device || self.status["monitor"]["monitor_muted"] != false;
        let narrow = ui.available_width() < 1100.;
        TopBottomPanel::top("monitor32")
            .exact_height(if narrow { 72. } else { 44. })
            .frame(
                Frame::new()
                    .inner_margin(Margin::symmetric(14, 6))
                    .fill(BAR),
            )
            .show_inside(ui, |ui| {
                let mut changed = false;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.;
                    if action(
                        ui,
                        if device { "Routing" } else { "Audio setup" },
                        !device && !self.offline,
                    )
                    .clicked()
                    {
                        self.monitor.setup = true;
                    }
                    ui.separator();
                    let (name, tint) = if self.offline {
                        ("Offline render", BLUE)
                    } else if !device {
                        ("Software only", DIM)
                    } else if silent {
                        ("Muted", GOLD)
                    } else {
                        ("Monitoring", TEAL)
                    };
                    ui.colored_label(tint, name);
                    if device {
                        let m = &self.status["monitor"];
                        let clipped =
                            num(&m["monitor_input_clips"]) + num(&m["monitor_output_clips"]) > 0.;
                        for (t, k) in [("IN", "monitor_input_peak"), ("OUT", "monitor_output_peak")]
                        {
                            ui.label(RichText::new(t).size(10.).color(DIM));
                            ui.add(
                                ProgressBar::new(num(&m[k]).clamp(0., 1.))
                                    .desired_width(48.)
                                    .desired_height(6.)
                                    .fill(if clipped { RED } else { TEAL }),
                            );
                        }
                        if clipped {
                            ui.colored_label(RED, "CLIP");
                        }
                    }
                    if let Some(n) = self.status["take_frames"].as_u64().filter(|_| self.live) {
                        ui.colored_label(RED, format!("Take {:.1}s", n as f32 / 48000.));
                    }
                    if !self.offline {
                        if ui
                            .add_enabled(
                                device,
                                Button::new(if silent { "Unmute" } else { "Mute" }),
                            )
                            .clicked()
                        {
                            self.toggle_mute()
                        }
                        ui.label("Output");
                        ui.scope(|ui| {
                            ui.spacing_mut().slider_width = 85.;
                            changed |= ui
                                .add(
                                    Slider::new(&mut self.monitor.level, 0.0..=1.0)
                                        .fixed_decimals(2),
                                )
                                .changed();
                        });
                        ui.add_enabled_ui(device, |ui| {
                            for (mix, label) in [(0., "Firmware"), (1., "Dry")] {
                                if pill(ui, label, self.monitor.dry == mix).clicked() {
                                    self.monitor.dry = mix;
                                    changed = true;
                                }
                            }
                        });
                        if ui
                            .add_enabled(
                                self.live,
                                Button::new(RichText::new("Stop · F6").color(RED)),
                            )
                            .clicked()
                        {
                            self.monitor_stop()
                        }
                    }
                });
                if changed && device {
                    self.send_mix();
                }
            });
    }
    fn send_mix(&mut self) {
        if !self.bridge.send(json!({"op":"monitor","volume":self.monitor.level,"gain":self.monitor.trim,"dry":self.monitor.dry})){self.warn("Control queue full. Check levels before continuing.")}
    }
    pub(crate) fn audio_setup(&mut self, ctx: &Context) {
        if !self.monitor.setup {
            return;
        }
        let mut open = true;
        let width = (ctx.content_rect().width() - 64.).clamp(320., 576.);
        Window::new("Audio setup").open(&mut open).collapsible(false).resizable(false).default_width(width).default_height(556.)
  .anchor(Align2::CENTER_CENTER,Vec2::ZERO).vscroll(true).max_height((ctx.content_rect().height()-90.).max(180.)).show(ctx,|ui|{
   ui.set_width(width);
   ui.spacing_mut().item_spacing.y=8.;
   let editable=!self.live&&self.busy.is_empty();
   ui.add_enabled_ui(editable,|ui|{
    ui.horizontal(|ui|{
     for (live,title) in [(false,"Buffered preview"),(true,"Live instrument")]{
      if pill(ui,title,!self.offline&&self.monitor.live_input==live).clicked(){
       if self.monitor.live_input!=live{self.monitor.take=false;}
       self.offline=false;self.monitor.live_input=live;
      }
     }
     ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
      if ui.button("Find devices").clicked(){self.job(json!({"op":"devices32"}));}
     });
    });
    ui.separator();
    if self.monitor.live_input{self.monitor.endpoint(ui,true);}
    self.monitor.endpoint(ui,false);
    if self.monitor.scanned&&self.monitor.devices.is_empty(){ui.colored_label(GOLD,"No enabled Windows audio endpoints. Connect an interface and scan again.");}
    if self.monitor.live_input {
     ui.horizontal(|ui|{
      ComboBox::from_id_salt("preset33").width(147.).selected_text(self.monitor.preset).show_ui(ui,|ui|{
       for (p,api,period,tx,lead) in [("Lowest latency","exclusive",144,128,432),("Balanced","exclusive",192,128,576),("Maximum stability","shared",0,256,1440),("Custom","shared",0,256,1440)]{
        if ui.selectable_label(self.monitor.preset==p,p).clicked(){
         self.monitor.preset=p;
         if p!="Custom"{ self.monitor.api=api;self.monitor.period=period;self.monitor.transfer=tx;self.monitor.target=lead; }
        }
       }
      });
      ui.label(format!("WASAPI {} · 48 kHz",self.monitor.api));
      ui.colored_label(GOLD,"Experimental");
     });
     if self.monitor.preset=="Custom" {
      ui.horizontal_wrapped(|ui|{
       ComboBox::from_id_salt("wasapi").width(106.).selected_text(self.monitor.api).show_ui(ui,|ui|{
        for mode in ["shared","exclusive","client3","reference"]{if ui.selectable_value(&mut self.monitor.api,mode,mode).changed(){self.monitor.period=0;}}
       });
       if self.monitor.api!="reference"{
        ComboBox::from_id_salt("period33").selected_text(if self.monitor.period==0{"Auto period".into()}else{format!("{} period",self.monitor.period)}).show_ui(ui,|ui|{
         for n in [0,48,64,96,128,144,192,256,384,480,512,1024]{ui.selectable_value(&mut self.monitor.period,n,if n==0{"Auto".to_string()}else{n.to_string()});}
        });
        ComboBox::from_id_salt("tx33").selected_text(format!("{} transfer",self.monitor.transfer)).show_ui(ui,|ui|{
         for n in [32,64,128,256,512,1024,2048]{ui.selectable_value(&mut self.monitor.transfer,n,n.to_string());}
        });
       }
      });
      if self.monitor.api!="reference" {
       self.monitor.target=self.monitor.target.max(self.monitor.transfer);
       ui.add(Slider::new(&mut self.monitor.target,self.monitor.transfer..=8192).text("Target frames"));
      }
     }
     if self.monitor.api=="exclusive"{ui.colored_label(GOLD,"Exclusive mode can temporarily block audio in other apps.");}
     if self.monitor.api!="reference" {
      ui.small(format!("{} frames / ARM transfer  ·  {:.1} ms software target  ·  physical delay unknown", self.monitor.transfer,self.monitor.target as f32/48.));
     }
    }
    if !self.monitor.live_input || self.monitor.api=="reference"{
    ui.horizontal(|ui|{
     ui.label("48 kHz · stereo");
     ComboBox::from_id_salt("frames32").selected_text(format!("{} frames",self.project.frames)).show_ui(ui,|ui|{
      for j in [32,64,128,256,512,1024,2048,4096]{ui.selectable_value(&mut self.project.frames,j,j.to_string());}
     });
     if !self.monitor.live_input{
      ComboBox::from_id_salt("lead32").selected_text(self.monitor.policy).show_ui(ui,|ui|{
       for p in ["safe","interactive","manual"]{ui.selectable_value(&mut self.monitor.policy,p,p);}
      });
      ui.checkbox(&mut self.monitor.looping,"Loop file");
     }
    });
    if self.monitor.live_input||self.monitor.policy=="manual"{
     ui.add(Slider::new(&mut self.project.blocks,1..=16).text("blocks"));
     ui.small(format!("{:.1} ms requested queue. Physical round trip is unmeasured.",self.project.frames as f32*self.project.blocks as f32/48.));
    }else{ui.small("Safe builds a deep queue. Interactive reduces lead after startup. Both delay control changes.");}
    }
    ui.checkbox(&mut self.monitor.protect,"Extra output protection");
    if self.monitor.live_input{
     ui.checkbox(&mut self.monitor.take,"Keep processed audio while unmuted for this session only");
     if self.monitor.take{ui.colored_label(GOLD,"Replaces the previous output. Up to 2 minutes in memory. Stop and Export to keep it.");}
    }
   });
   ui.separator();
   let mut changed=false;
   if self.monitor.live_input{changed|=ui.add(Slider::new(&mut self.monitor.trim,0.0..=4.0).text("Input gain")).changed();}
   changed|=ui.add(Slider::new(&mut self.monitor.level,0.0..=1.0).text("Master output")).changed();
   changed|=ui.add(Slider::new(&mut self.monitor.dry,0.0..=1.0).text("Dry mix")).changed();
   if changed&&self.live&&self.monitor.hardware{self.send_mix();}
   if self.live{
    let m=&self.status["monitor"];
    if self.monitor.hardware{
     for (s,k)in[("Device period","monitor_period_ms"),("Input latency","monitor_input_ms"),("Output latency","monitor_output_ms"),("Queue","monitor_queue_ms")]{
      if let Some(t)=m[k].as_f64(){row(ui,s,format!("{t:.1} ms"),TEAL);}
     }
     if let Some(ms)=m["monitor_pipeline_ms"].as_f64(){
        row(ui,"Software queue",format!("{ms:.1} ms"),GOLD);
     }
     if let Some(t)=m["monitor_present_ms"].as_f64(){row(ui,"Estimated presentation",format!("{t:.2} ms"),TEAL);}
     if let Some(t)=m["monitor_service_ms"].as_f64(){row(ui,"ARM service",format!("{t:.2} ms"),TEAL);}
     if let Some(t)=m["monitor_device_cpu_pct"].as_f64(){row(ui,"Device CPU",format!("{t:.1}% of one core · avg"),TEAL);}
     if let Some(t)=m["monitor_discarded"].as_u64(){ui.small(format!("Recovered {} times · {t} stale frames removed",txt(&m["monitor_recoveries"])));}
     if num(&m["monitor_underruns"])>0. {ui.colored_label(GOLD,"Gaps detected. Stop and increase the target, or use buffered preview.");}
     ui.small("Physical round trip unmeasured.");
     ui.small(format!("Device gaps {}   Input overruns {}   Discontinuities {}",txt(&m["monitor_underruns"]),txt(&m["monitor_overruns"]),txt(&m["monitor_discontinuities"])));
     ui.small(txt(&m["monitor_conversion"]));
    }
    if ui.button("Stop session").clicked(){self.monitor_stop();}
   }else{
    if self.monitor.live_input{ui.colored_label(GOLD,"Experimental. Use headphones, disconnect speakers and start with the interface turned down. No recording by default.");}
    else{ui.small("Use headphones. Playback starts muted. Stop before seeking. Seeking starts the firmware from reset.");}
    if !self.ready{ui.colored_label(GOLD,"Load firmware before starting.");}
    ui.horizontal(|ui|{
     if ui.add_enabled(editable&&self.ready&&!self.offline&&self.monitor.valid(),Button::new(if self.monitor.live_input{"Open input + output muted"}else{"Open output muted"})).clicked(){
      self.monitor.armed=true;self.execute("start");self.monitor.setup=false;
     }
     if !self.monitor.live_input&&ui.add_enabled(editable&&self.ready,Button::new("Run without devices")).clicked(){
      self.offline=false;self.execute("start");self.monitor.setup=false;
     }
    });
   }
  });
        self.monitor.setup &= open;
        if !self.monitor.setup {
            self.monitor.take = false;
        }
    }
}
#[cfg(test)]
mod check {
    use super::*;
    #[test]
    fn disarmed_and_unrouted_by_default() {
        let m = Monitor::default();
        assert!(!m.armed && !m.hardware && !m.valid());
        assert_eq!(m.route, "right");
        assert!(m.level <= 0.05 && m.protect);
    }
    #[test]
    fn missing_or_wrong_direction_endpoint_is_rejected() {
        let mut m = Monitor::default();
        m.devices.push(json!({"id":"x","outputs":2,"inputs":0}));
        m.output = "x".into();
        assert!(m.valid());
        m.live_input = true;
        m.input = "x".into();
        assert!(!m.valid());
    }
}
