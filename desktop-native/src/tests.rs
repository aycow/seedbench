use super::*;
fn pins(seed: bool) -> Vec<Pin> {
    board_pins(
        seed,
        &json!({"analog":[15,16,17,18,19,20,21,22,23,24,25,28,31,32],"pads":["D9","E10","E9","E8","E7","E6","E5","B6","B2","B1","B4","B7","B8","B3","B5","C7","C1","C5","C4","C2","C3","C6","C9","C8","E1","E2","E3","D10","E4","B10","B9","C10","D8"]}),
    )
}
#[test]
fn project_and_preferences() {
    let mut p = Project::default();
    assert_eq!(p.board, "seed3");
    p.prefs = json!({"library":true});
    assert!(p.valid(&pins(true)));
    let q: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    assert_eq!(p.panel(), q.panel());
    assert_eq!(q.prefs["library"], true);
    p.prefs = json!([]);
    assert!(!p.valid(&pins(true)));
    p.prefs = Value::Null;
    assert!(p.valid(&pins(true)));
    p.parts[0].value = json!(-1);
    assert!(!p.valid(&pins(true)));
}
#[test]
fn pinout() {
    let a = pins(true);
    assert_eq!(a.len(), 41);
    assert_eq!(a[0].id, "D0");
    assert_eq!(a[21].adc, "A0");
    assert_eq!(a[34].adc, "A11");
    assert_eq!(a[36].id, "D30");
    assert_eq!(a[37].desc, "3V3 D");
    let b = pins(false);
    assert_eq!(b.len(), 51);
    assert_eq!(b.iter().find(|p| p.pad == "C5").unwrap().adc, "A2");
}
#[test]
fn incompatible_or_used() {
    let mut p = Project::default();
    let a = pins(true);
    assert!(!p.connect(0, 0, &a[6]));
    assert!(!p.connect(0, 0, &a[22]));
    assert!(!p.connect(5, 0, &a[21]));
    assert!(p.connect(0, 0, &a[23]));
    assert_eq!(p.panel()["controls"][0]["pin"], "A2");
    p.parts[4].wires[1].pin.clear();
    assert_eq!(items(&p.panel()["controls"]).len(), 6);
}
#[test]
fn pull_and_turn() {
    let mut p = Project::default();
    let a = p.parts[0].terminal(0);
    p.parts[0].rotation = 180.;
    assert!((a.x - p.parts[0].terminal(0).x - 108.).abs() < 0.01);
    p.parts[0].value = json!(0.75);
    assert_eq!(p.parts[0].readout(), "75.0 %");
    assert_eq!(p.panel()["controls"][0]["initial"], 0.75);
}
#[test]
fn transform() {
    let xy = pos2(-451., 217.);
    for z in [0.24, 1., 2.5, 4.5] {
        let cam = Camera {
            center: pos2(616., 742.),
            zoom: z,
        };
        assert!(xy.distance(cam.inverse(cam.at(xy))) < 0.001)
    }
}
#[test]
fn directional_menu() {
    for n in 4..=8 {
        assert_eq!(workbench::sector(Vec2::ZERO, n), None);
        for i in 0..n {
            assert_eq!(
                workbench::sector(
                    Vec2::angled(
                        i as f32 * std::f32::consts::TAU / n as f32 - std::f32::consts::FRAC_PI_2
                    ) * 85.,
                    n
                ),
                Some(i)
            )
        }
    }
}
#[test]
fn fft_reference() {
    let s = (0..1024)
        .map(|i| [(std::f32::consts::TAU * 20. * i as f32 / 1024.).sin() * 0.5; 2])
        .collect::<Vec<_>>();
    let spec = sound::spectrum(&s);
    assert!((spec[20] + 6.0206).abs() < 0.01);
    assert!(spec[100] < -90.0);
}

#[test]
#[ignore = "requires prepared checkout and pinned firmware"]
fn real_pipe_and_replay() {
    std::env::set_current_dir(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap(),
    )
    .unwrap();
    let b = Bridge::new(Context::default());
    let ask = |v: Value| {
        assert!(b.send(v));
        let t = Instant::now();
        loop {
            if let Some(r) = b.poll() {
                assert_eq!(r.error, "");
                break r;
            }
            assert!(t.elapsed().as_secs() < 120);
            std::thread::sleep(Duration::from_millis(15))
        }
    };
    let p = Project::default();
    let h = ask(json!({"op":"image","firmware":p.firmware})).data["hash"].clone();
    let clip = ask(json!({"op":"audio","path":"demo","binary":true}));
    assert_eq!(clip.audio.len(), 96000);
    let mut start = json!({"op":"start","board":"seed3","firmware":p.firmware,"hash":h,"panel":p.panel(),"binary":true,"frames":512,"blocks":4,"record":true});
    let r = ask(start.clone());
    assert_eq!(r.data["muted"], true);
    ask(json!({"op":"control","events":[{"id":"bypass","value":true}]}));
    let deadline = Instant::now() + Duration::from_secs(20);
    let q = loop {
        std::thread::sleep(Duration::from_millis(100));
        let q = ask(json!({"op":"status"}));
        if q.data["controls"]["BoardLED"]["value"] == true || Instant::now() > deadline {
            break q;
        }
    };
    assert!(q.data["health"]["instructions"].as_u64().unwrap() > 100000);
    assert_eq!(q.data["controls"]["BoardLED"]["value"], true);
    assert_eq!(ask(json!({"op":"pause"})).data["paused"], true);
    ask(json!({"op":"stop"}));
    let path = format!("out/native-replay-{}.json", std::process::id());
    ask(json!({"op":"events","path":path}));
    start["op"] = json!("render");
    start["replay"] = json!(path);
    let one = ask(start.clone());
    let two = ask(start);
    assert_eq!(one.audio, two.audio);
    assert_eq!(&one.audio[90000..91000], &clip.audio[89904..90904]);
    std::fs::remove_file(path).unwrap();
    let h = ask(json!({"op":"image","firmware":"example:ambience"})).data["hash"].clone();
    let render = |mix: f32, decay: f32| {
        let mut panel = p.panel();
        panel["controls"][0]["initial"] = json!(mix);
        panel["controls"][1]["initial"] = json!(decay);
        ask(json!({"op":"render","board":"seed3","firmware":"example:ambience","hash":h,"panel":panel,"binary":true})).audio
    };
    let dry = render(0., 0.);
    assert_eq!(&dry[96..], &clip.audio);
    let wet = render(1., 0.);
    let sustain = render(1., 1.);
    assert_ne!(dry, wet);
    assert_ne!(wet, sustain);
    // ADC full scale is 65535/65536 in stock AdcHandle::GetFloat.
    // Until the shortest comb returns, only the 1/65536 dry residual
    // remains. Integer codec conversion can leave a single negative LSB.
    assert!(wet[96..1249]
        .iter()
        .flatten()
        .all(|v| *v == 0. || *v == -1. / 32768.));
    assert!(wet[1249..1423].iter().flatten().any(|v| v.abs() > 0.001));
    assert_eq!(&wet[96..2402], &sustain[96..2402]);
    drop(b);
}
// Exercise the production panels with egui input events in memory. No OS pointer,
// GPU window, physical device or WebView required.
#[test]
#[ignore = "requires the prepared Python host and controls ELF"]
fn pointer_and_workspace_sync() {
    use eframe::App;
    std::env::set_current_dir(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap(),
    )
    .unwrap();
    let ctx = Context::default();
    theme(&ctx);
    let t = Instant::now();
    let mut a = Studio {
        monitor: Default::default(),
        analysis: Default::default(),
        local: Default::default(),
        prefs: Default::default(),
        bridge: Bridge::new(ctx.clone()),
        tex: Kit::new(&ctx),
        project: Project::default(),
        meta: Value::Null,
        pins: vec![],
        bench: Bench {
            zoom: 1.,
            ..Default::default()
        },
        audio: Audio::default(),
        undo: VecDeque::new(),
        redo: vec![],
        tab: 0,
        drawer: 0,
        ready: false,
        backend_ready: false,
        source_intro: false,
        first_frame: true,
        software_device: None,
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
        qa: Test::new(&[], t, String::new()),
        filter: String::new(),
        bank: "FLASH".into(),
        reg: "sai".into(),
        artifact: String::new(),
        clip: String::new(),
        opened_at: t,
    };
    let mut frame = eframe::Frame::_new_kittest();
    let mut step = |a: &mut Studio, events: Vec<Event>| {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1366., 768.))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| a.update(ctx, &mut frame));
        assert!(a.fault.is_empty(), "{}", a.fault);
    };
    a.job(json!({"op":"info"}));
    while !a.ready {
        assert!(t.elapsed().as_secs() < 30);
        step(&mut a, vec![]);
        std::thread::sleep(Duration::from_millis(15));
    }
    assert!(a.backend_ready && !a.first_frame);
    // A late info reply must never replace an open or edited project.
    a.project.name = "Edited while connecting".into();
    a.bridge.send(json!({"op":"info"}));
    a.backend_ready = false;
    while !a.backend_ready {
        assert!(t.elapsed().as_secs() < 30);
        step(&mut a, vec![]);
        std::thread::sleep(Duration::from_millis(15));
    }
    assert_eq!(a.project.name, "Edited while connecting");
    assert!(a.ready && a.busy.is_empty());
    let button = |pos, pressed, button| Event::PointerButton {
        pos,
        pressed,
        button,
        modifiers: Modifiers::NONE,
    };
    let mut drag = |a: &mut Studio, p: Pos2, q: Pos2| {
        step(a, vec![Event::PointerMoved(p)]);
        step(a, vec![button(p, true, PointerButton::Primary)]);
        step(a, vec![Event::PointerMoved(q)]);
        step(a, vec![button(q, false, PointerButton::Primary)]);
    };
    let original = a.bench.pan;
    let before = a.project.panel();
    let blank = pos2(594., 204.);
    let offset = vec2(47., -18.);
    drag(&mut a, blank, blank + offset);
    assert_eq!(a.bench.pan, original + offset);
    assert_eq!(a.project.panel(), before);
    drag(&mut a, blank + offset, blank);
    assert_eq!(a.bench.pan, original);
    drag(&mut a, pos2(227., 385.), pos2(227., 355.));
    let changed = a.project.parts[0].v();
    assert!(changed > 0.5);
    drag(&mut a, pos2(28., 132.), pos2(28., 132.));
    assert_eq!(a.tab, 1);
    drag(&mut a, pos2(288., 420.), pos2(288., 450.));
    let rack = a.project.parts[0].v();
    assert!(rack < changed);
    drag(&mut a, pos2(28., 82.), pos2(28., 82.));
    assert_eq!(a.tab, 0);
    assert_eq!(a.project.parts[0].v(), rack);
    assert_eq!(a.project.panel()["controls"][0]["initial"], json!(rack));
    let origin = pos2(594., 204.);
    step(
        &mut a,
        vec![
            Event::PointerMoved(origin),
            button(origin, true, PointerButton::Secondary),
        ],
    );
    assert!(a.bench.menu.is_some());
    let pick = origin - vec2(0., 98.);
    step(&mut a, vec![Event::PointerMoved(pick)]);
    step(&mut a, vec![button(pick, false, PointerButton::Secondary)]);
    assert_eq!(a.project.parts.len(), 7);
    a.history(false);
    assert_eq!(a.project.parts.len(), 6);
    a.history(true);
    assert_eq!(a.project.parts.len(), 7);
    a.select_board(false);
    assert_eq!(a.project.board, "seed2-dfm");
    assert_eq!(a.pins.len(), 51);
}
#[test]
fn integrated_contacts_and_dpi() {
    for &kind in &TYPES {
        for angle in [0., 90., 180., 270.] {
            let mut p = Part::new(kind, "x", "test", 380., -91., &[], 1);
            p.rotation = angle;
            let n = p.outward();
            for j in 0..p.wires.len() {
                let v = p.terminal(j) - p.position();
                assert!((v.dot(n) - p.reach()).abs() < 0.01);
                assert!(v.dot(n.rot90()).abs() < 20.01);
                assert!(v.length() - 26. < 35.);
                for dpi in [1., 1.25, 1.5, 2.] {
                    let cam = Camera {
                        center: pos2(707., 411.),
                        zoom: 1.32,
                    };
                    let pixel = (cam.at(p.terminal(j)).to_vec2() * dpi).round();
                    let pt = cam.inverse((pixel / dpi).to_pos2());
                    assert!(pt.distance(p.terminal(j)) < 0.6);
                }
            }
        }
    }
}
#[test]
fn cached_geometry_and_motion() {
    for seed in [true, false] {
        let mut p = Project::default();
        if !seed {
            p.board = "seed2-dfm".into();
        }
        let pads = pins(seed);
        let mut c = routes::Cache::default();
        c.update(&p, &pads);
        assert_eq!(c.wires.len(), 8);
        for w in &c.wires {
            let (i, j) = w.source;
            let part = &p.parts[i];
            let a = part.terminal(j);
            let b = pads[w.pad].xy;
            assert_eq!(w.points[0], a);
            assert_eq!(w.points.last(), Some(&b));
            assert!(w.hit(a, 1.25));
            assert!((w.points[1] - a).dot(part.outward()) > 0.);
            assert!(w.points.iter().all(|v| v.is_finite()));
            if seed {
                assert!(w.points[1..w.points.len() - 1]
                    .iter()
                    .all(|q| q.x.abs() >= 255. || q.y.abs() >= 90.));
            }
        }
        p.parts[0].value = json!(0.75);
        p.parts[0].label = "abc".into();
        c.update(&p, &pads);
        assert_eq!(c.builds, 1);
        p.parts[0].wires[0]
            .points
            .push([("x".into(), -290.), ("y".into(), 165.)].into());
        c.update(&p, &pads);
        p.parts[0].x -= 36.;
        c.update(&p, &pads);
        assert_eq!(c.builds, 3);
        assert_eq!(c.wires[0].points[1], pos2(-290., 165.));
        assert_eq!(c.wires[0].points[0], p.parts[0].terminal(0));
        p.parts[1].wires[0].orthogonal = true;
        c.update(&p, &pads);
        assert!(c.wires[1]
            .points
            .windows(2)
            .all(|p| p[0].x == p[1].x || p[0].y == p[1].y));
    }
}
#[test]
fn layout_preserves_manual_placement() {
    let mut p = Project::default();
    p.parts[0].more.insert("manual".into(), json!(true));
    p.parts[0].x = -441.;
    let panel = p.panel();
    routes::arrange(&mut p, &pins(true));
    assert_eq!(panel, p.panel());
    assert_eq!(p.parts[0].x, -441.);
    for (i, a) in p.parts.iter().enumerate() {
        assert!(p.parts[..i]
            .iter()
            .all(|b| a.position().distance(b.position()) > 114.));
    }
}
#[test]
fn menu_edges_and_angular_wrap() {
    for dims in [vec2(1024., 660.), vec2(1920., 1080.), vec2(1366., 768.)] {
        let r = Rect::from_min_size(Pos2::ZERO, dims);
        for pt in [
            r.left_top(),
            r.left_bottom(),
            r.right_bottom(),
            r.right_top(),
        ] {
            let q = workbench::menu_center(pt, r);
            assert!(r.shrink(144.).contains(q));
            assert!(workbench::sector(Vec2::splat(12.), 7).is_none());
        }
    }
    let a = vec2(-90., 1.);
    let b = vec2(-90., -1.);
    assert!((workbench::turn(a, b) - 0.02222).abs() < 0.001);
    assert!(workbench::turn(b, a) < 0.);
    assert_eq!(workbench::turn(Vec2::ZERO, b), 0.);
}
/// Bound raster cache growth from zoom-dependent device and PCB text.
/// The negative control bypasses the size quantizer, with identical text,
/// positions and logical scales. This measures atlas area, not process RSS.
#[test]
fn zoom_text_atlas_is_bounded() {
    fn area(quantize: bool) -> usize {
        let ctx = Context::default();
        theme(&ctx);
        let mut peak = 0;
        for n in 0..180 {
            let z = 1.25 + n as f32 * 0.003;
            let mut raw = RawInput {
                max_texture_side: Some(4096),
                ..Default::default()
            };
            raw.viewports
                .get_mut(&ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(1.5);
            let _ = ctx.run(raw, |ctx| {
                let p = ctx.debug_painter();
                for (i, (h, t)) in [
                    (13.2, "Expression"),
                    (8.7, "STM32H750"),
                    (6.5, "ARM  Cortex-M7"),
                    (9., "SDRAM"),
                    (11., "88.8 %"),
                ]
                .iter()
                .enumerate()
                {
                    let o = pos2(75., 50. + 60. * i as f32);
                    if quantize {
                        mono(&p, o, MID, t, h * z, FG);
                    } else {
                        p.text(o, MID, *t, FontId::monospace(h * z), FG);
                    }
                }
            });
            let [w, h] = ctx.fonts(|f| f.font_image_size());
            peak = peak.max(w * h);
        }
        peak
    }
    let discrete = area(true);
    let continuous = area(false);
    eprintln!("peak atlas texels, discrete {discrete}, continuous {continuous}");
    assert!(discrete <= 4096 * 128);
    assert!(continuous > discrete * 2);
}

#[test]
fn studio_registration() {
    let m: Value = serde_json::from_str(include_str!("../assets/hardware/manifest.json")).unwrap();
    assert_eq!(m["schema"], 1);
    for seed in [true, false] {
        let a = &m["assets"][if seed { "seed3" } else { "seed2-dfm" }];
        let pads = a["pads"].as_array().unwrap();
        let refs = pins(seed);
        assert_eq!(refs.len(), pads.len());
        for (model, art) in refs.iter().zip(pads) {
            assert_eq!(model.pad, art["pad"].as_str().unwrap());
            let coord = |i: usize| (num(&art["uv"][i]) - 0.5) * num(&a["world"][i]);
            let point = pos2(coord(0), coord(1));
            assert!(model.xy.distance(point) < 0.001);
            for dpi in [1., 1.25, 1.5, 2.] {
                for zoom in [0.5, 1., 1.5, 2., 3., 5.] {
                    let cam = Camera {
                        center: pos2(961.3, 534.),
                        zoom,
                    };
                    let pointer = (cam.at(point).to_vec2() * dpi).round() / dpi;
                    assert!(cam.at(model.xy).distance(pointer.to_pos2()) < 0.72);
                    let closest = refs
                        .iter()
                        .min_by(|a, b| {
                            a.xy.distance(cam.inverse(pointer.to_pos2()))
                                .total_cmp(&b.xy.distance(cam.inverse(pointer.to_pos2())))
                        })
                        .unwrap();
                    assert_eq!(closest.pad, model.pad);
                }
            }
        }
    }
    for kind in TYPES {
        for x in [-376., 398.] {
            let mut part = Part::new(kind, "source", "Test", x, -61., &[], 0);
            let ports = m["terminals"][kind].as_array().unwrap();
            assert_eq!(ports.len(), part.wires.len());
            for angle in [0., 90., 180., 270.] {
                part.rotation = angle;
                for (j, pt) in ports.iter().enumerate() {
                    let delta = emath::Rot2::from_angle(angle.to_radians())
                        * vec2(num(&pt[0]) * part.side(), num(&pt[1]));
                    assert!(part.terminal(j).distance(part.position() + delta) < 0.001);
                }
            }
        }
    }
}
#[test]
fn studio_layers_shared() {
    let ctx = Context::default();
    let kit = Kit::new(&ctx);
    if kit.legacy() {
        return;
    }
    let doc: Value =
        serde_json::from_str(include_str!("../assets/hardware/manifest.json")).unwrap();
    let assets = doc["assets"].as_object().unwrap();
    let _ = ctx.run(Default::default(), |ctx| {
        let painter = ctx.debug_painter();
        for name in assets.keys() {
            for _ in 0..48 {
                kit.draw(&painter, name, pos2(96., 96.), 1., 0., Color32::WHITE);
            }
        }
    });
    let stats = kit.metrics();
    let mut rgba = 0;
    for (name, a) in assets {
        assert_eq!(stats["layers"][name]["loads"], 1);
        rgba += a["rgba"].as_u64().unwrap();
    }
    assert_eq!(stats["resident"], rgba);
    assert!(rgba < 32 * 1024 * 1024);
    assert!(kit.metrics()["layers"].as_object().unwrap().len() == 18);
    for _ in 0..650 {
        let _ = ctx.run(Default::default(), |ctx| kit.sweep(ctx));
    }
    assert_eq!(kit.metrics()["resident"], 0);
}
#[test]
fn appearance_and_gpio() {
    let mut p = Project::default();
    let signals = p.panel();
    for (n, s) in [(1, "Slider"), (3, "Amber"), (5, "Footswitch")] {
        p.parts[n].more.insert("appearance".into(), json!(s));
    }
    let saved: Project = serde_json::from_value(serde_json::to_value(&p).unwrap()).unwrap();
    assert_eq!(saved.panel(), signals);
    assert_eq!(finish(&saved.parts[5]), "Footswitch");
    assert_eq!(signal(&json!({"value":true,"duty":0.25})), 0.25);
    assert_eq!(signal(&json!({"value":true})), 1.);
    assert_eq!(signal(&Value::Null), 0.);
}

#[test]
fn rotated_label_clearance() {
    use crate::workbench::terminal_label_offset;
    for kind in TYPES {
        for x in [-420., 420.] {
            let mut part = Part::new(kind, "a", "A", x, 20., &[], 0);
            for angle in [0., 90., 180., 270.] {
                part.rotation = angle;
                let direction = part.outward();
                let offset = terminal_label_offset(direction);
                // Keep text forward of the ferrule, clear of the insulation,
                // and distinct from the other two quadrature contacts.
                assert!(offset.dot(direction) > 12.);
                assert!(offset.dot(direction.rot90()).abs() > 7.5);
                for j in 0..part.wires.len() {
                    let label = part.terminal(j) + offset;
                    for other in 0..part.wires.len() {
                        assert!(label.distance(part.terminal(other)) > 15.);
                    }
                }
            }
        }
    }
}

#[test]
fn fitted_labels_respect_width_and_utf8() {
    let ctx = Context::default();
    let _ = ctx.run(Default::default(), |ctx| {
        let p = ctx.debug_painter();
        let f = FontId::proportional(13.);
        let s = "Åudio — long project name";
        assert_eq!(fitted(&p, s, f.clone(), 1000.), s);
        assert_eq!(fitted(&p, s, f.clone(), 0.), "");
        let t = fitted(&p, s, f.clone(), 45.);
        assert!(t.ends_with('…'));
        assert!(p.layout_no_wrap(t, f, FG).size().x <= 45.);
    });
}
