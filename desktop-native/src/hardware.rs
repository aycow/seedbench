use super::*;
// Procedural material atlas. Normalized radius keeps texture cost independent of DPI.
pub fn material(ctx: &Context, mode: usize) -> TextureHandle {
    let n = 320;
    let mut img = ColorImage::filled([n, n], Color32::TRANSPARENT);
    for j in 0..n {
        for i in 0..n {
            let x = (i as f32 - 159.5) / 159.;
            let y = (j as f32 - 159.5) / 159.;
            let r = x.hypot(y);
            if r > 1. {
                continue;
            }
            let a = y.atan2(x);
            let light = (-x * 0.35 - y * 0.82) / r;
            let grain = (r * 345.).sin() * 2.8;
            let cut = (a * 58.).cos() * 18.;
            let g = if r > 0.98 {
                47. + light * 31.
            } else if r > 0.91 {
                14.
            } else if r > 0.87 {
                92. + light * 76. + cut
            } else if r > 0.82 {
                42. + light * 31. + cut
            } else if r > 0.745 {
                32. + light * 30. + cut
            } else if r > 0.72 {
                16.
            } else if r > 0.695 {
                56. + light * 45.
            } else if mode == 1 {
                79. + grain + (a * 2. + 0.8).cos() * 23. + light * 14.
            } else {
                54. + grain * 0.65 - 22. * y - 20. * x - 17. * r + 4. * (a * 2.).cos()
            };
            let c = if mode >= 2 && r < 0.79 {
                let l = if mode == 2 { 0.38 } else { 1. };
                let spec =
                    ((-((x + 0.28).powi(2) + (y + 0.38).powi(2)) * 12.).exp() * 105.).min(95.);
                let b = (1. - y * 0.33 - x * 0.23 - 0.28 * r) * l;
                [209. * b + spec, 55. * b + spec, 39. * b + spec]
            } else {
                [g * 0.94, g, g * 1.09]
            };
            img[(i, j)] = Color32::from_rgba_unmultiplied(
                c[0] as u8,
                c[1] as u8,
                c[2] as u8,
                ((1. - r) * 240.).min(1.).mul_add(255., 0.) as u8,
            )
        }
    }
    ctx.load_texture(format!("knurl-{mode}"), img, TextureOptions::LINEAR)
}
fn texture(p: &Painter, o: Pos2, r: f32, t: &TextureHandle) {
    p.image(
        t.id(),
        Rect::from_center_size(o, Vec2::splat(2. * r)),
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        Color32::WHITE,
    );
}
pub fn knob(p: &Painter, kit: &Kit, o: Pos2, r: f32, v: f32, c: Color32, hot: bool, enabled: bool) {
    let c = if enabled { c } else { DIM };
    if kit.legacy() {
        dot(
            p,
            o + vec2(1., r * 0.11),
            r * 1.09,
            Color32::from_black_alpha(76),
        );
        dot(
            p,
            o + vec2(0., r * 0.08),
            r * 1.02,
            Color32::from_black_alpha(121),
        );
        texture(p, o, r, &kit.old[0]);
    } else {
        kit.draw(
            p,
            "shade",
            o + vec2(0.055, 0.104) * r,
            r / 36.,
            0.,
            Color32::from_black_alpha(149),
        );
        kit.draw(p, "pot", o, r / 37., 0., Color32::WHITE);
    }
    let dir = |a: f32| Vec2::angled(2.35 + a * 4.724);
    if r > 21. {
        for i in 0..=40 {
            let x = i as f32 / 40.;
            let d = dir(x);
            line(
                p,
                o + d * r * 1.14,
                o + d * r * if i % 5 == 0 { 1.26 } else { 1.20 },
                (r * 0.025).max(1.),
                if x <= v {
                    c.gamma_multiply(0.82)
                } else {
                    rgb(0x515964)
                },
            )
        }
    }
    let a = v.clamp(0., 1.);
    for (n, col) in [(1., EDGE), (a, c)] {
        let pts = (0..=60)
            .map(|i| o + dir(n * i as f32 / 60.) * r * 1.053)
            .collect::<Vec<_>>();
        p.add(Shape::line(pts, Stroke::new((r * 0.052).max(1.6), col)));
    }
    let d = dir(a);
    line(
        p,
        o + d * r * 0.32,
        o + d * r * 0.795,
        r * 0.078,
        Color32::from_black_alpha(160),
    );
    // Recessed ivory inlay. The value rotates, the painted highlights stay put.
    line(
        p,
        o + d * r * 0.34,
        o + d * r * 0.78,
        (r * 0.059).max(1.),
        rgb(0xf4efdb),
    );
    if hot {
        p.circle_stroke(o, r * 1.34, (1., c.gamma_multiply(0.55)));
    }
}
fn legacy_device(
    kit: &Kit,
    p: &Painter,
    tex: &[TextureHandle],
    k: &str,
    o: Pos2,
    z: f32,
    v: f32,
    hot: bool,
    angle: f32,
) {
    let rot = emath::Rot2::from_angle(angle.to_radians());
    let q = |x, y| o + rot * (vec2(x, y) * z);
    let r = |x: f32, y: f32, w: f32, h: f32| {
        Rect::from_two_pos(q(x - w / 2., y - h / 2.), q(x + w / 2., y + h / 2.))
    };
    if z < 0.33 {
        dot(p, o, 29. * z, if v > 0. { TEAL } else { DIM });
        return;
    }
    match k {
        "pot" | "adc" | "encoder" => {
            let e = k == "encoder";
            if e {
                dot(p, q(1., 5.), 40. * z, Color32::from_black_alpha(145));
                texture(p, o, 38. * z, &tex[1]);
                for i in 0..24 {
                    let u = Vec2::angled(
                        std::f32::consts::TAU * i as f32 / 24. - std::f32::consts::FRAC_PI_2,
                    );
                    line(
                        p,
                        o + u * 40. * z,
                        o + u * if i % 6 == 0 { 46. } else { 43. } * z,
                        z * 1.6,
                        if i == (v as i32).rem_euclid(24) {
                            VIOLET
                        } else {
                            FAINT
                        },
                    )
                }
                let u = Vec2::angled(std::f32::consts::TAU * v / 24. - std::f32::consts::FRAC_PI_2);
                dot(p, o + u * 23. * z, 3.4 * z, rgb(0x171519));
                dot(p, o + u * 23. * z, 2.2 * z, VIOLET);
                dot(p, o, 16. * z, rgb(0x121418));
                texture(p, o, 15. * z, &tex[0]);
                if hot {
                    p.circle_stroke(o, 16. * z, (z, VIOLET));
                }
            } else {
                knob(p, kit, o, 37. * z, v, TEAL, hot, true);
            }
        }
        "button" => {
            fill(p, r(0., 2., 68., 68.), 6, rgb(0x30343a));
            for x in [-29., 29.] {
                for y in [-29., 29.] {
                    dot(p, q(x, y), 3. * z, FAINT);
                    line(p, q(x - 2., y), q(x + 2., y), z, BG);
                }
            }
            dot(p, q(0., 4.), 38. * z, Color32::BLACK);
            texture(p, o, (37. - v * 3.) * z, &tex[if v > 0. { 2 } else { 3 }]);
        }
        "toggle" | "input" => {
            dot(p, q(0., 3.), 35. * z, Color32::BLACK);
            let a = 1. - 2. * v;
            let hull = (0..6)
                .map(|i| o + Vec2::angled(i as f32 * std::f32::consts::TAU / 6.) * 34. * z)
                .collect();
            p.add(Shape::convex_polygon(
                hull,
                rgb(0x939ba5),
                Stroke::new(z, FG),
            ));
            for (rr, col) in [
                (26., 0x35393d),
                (24., 0xd7dce0),
                (21., 0x737b82),
                (19., 0x32383b),
                (16., 0x14171a),
            ] {
                dot(p, o, rr * z, rgb(col))
            }
            for (x, w, c) in [
                (0., 21., 0x474e58),
                (0., 18., 0xaeb6bd),
                (-3., 7., 0xe5eaee),
            ] {
                line(p, q(x, 0.), q(x, 24. * a), w * z, rgb(c))
            }
            dot(p, q(0., 25. * a), 10. * z, rgb(0x9097a3));
            texture(p, q(0., 24. * a), 10. * z, &tex[1]);
            dot(p, q(-3., 24. * a - 3.), 2. * z, FG);
        }
        "expression" => {
            fill(p, r(2., 4., 55., 87.), 7, Color32::BLACK);
            fill(p, r(0., 0., 54., 84.), 6, rgb(0x444c56));
            fill(p, r(0., 0., 49., 79.), 5, rgb(0x181b21));
            for x in [-27., 27.] {
                dot(p, q(x, 12.), 5. * z, BG);
                texture(p, q(x, 12.), 4. * z, &tex[1]);
            }
            for i in 0..12 {
                let y = -33. + 6. * i as f32;
                line(p, q(-18., y), q(16., y), 3. * z, rgb(0x3b424b));
                line(p, q(-17., y - 1.), q(15., y - 1.), z, rgb(0x505861))
            }
            line(p, q(-19., 12.), q(18., 12.), 3. * z, rgb(0x101318));
            line(
                p,
                q(-16., 33. - 66. * v),
                q(16., 33. - 66. * v),
                2. * z,
                BLUE,
            );
            line(p, q(23., 33.), q(23., 33. - 66. * v), 3. * z, BLUE);
        }
        _ => {
            if v > 0. {
                for s in 1..=9 {
                    dot(
                        p,
                        o,
                        (22. + s as f32 * 2.4) * z,
                        Color32::from_rgba_unmultiplied(101, 240, 159, 8),
                    )
                }
            }
            dot(p, q(0., 3.), 30. * z, Color32::BLACK);
            dot(p, o, 29. * z, rgb(0x929b9f));
            dot(p, o, 26. * z, rgb(0x1c2025));
            dot(
                p,
                o,
                21. * z,
                if v > 0. { rgb(0x29bf77) } else { rgb(0x22433a) },
            );
            dot(
                p,
                q(-2., -2.),
                18. * z,
                if v > 0. { rgb(0x87f9aa) } else { rgb(0x33564a) },
            );
            dot(p, o, 15. * z, OK.gamma_multiply(v.clamp(0., 1.) * 0.8));
            for i in 0..16 {
                let a = 3.25 + i as f32 * 0.077;
                dot(
                    p,
                    o + Vec2::angled(a) * z * 15.,
                    z * 1.4,
                    Color32::from_white_alpha(88),
                );
            }
            dot(p, q(-6., -8.), 4. * z, Color32::from_white_alpha(149));
        }
    }
}

pub fn finish(part: &Part) -> &str {
    part.more
        .get("appearance")
        .and_then(Value::as_str)
        .unwrap_or("")
}
pub fn signal(state: &Value) -> f32 {
    if let Some(d) = state["duty"].as_f64() {
        d.clamp(0., 1.) as f32
    } else if state["value"] == true {
        1.
    } else {
        num(&state["value"]).clamp(0., 1.)
    }
}
pub fn device(p: &Painter, kit: &Kit, k: &str, o: Pos2, z: f32, v: f32, hot: bool, angle: f32) {
    part_art(p, kit, k, o, z, v, hot, angle, "", false, 1.)
}
pub fn part_art(
    p: &Painter,
    kit: &Kit,
    k: &str,
    o: Pos2,
    z: f32,
    v: f32,
    hot: bool,
    angle: f32,
    variant: &str,
    held: bool,
    side: f32,
) {
    if kit.legacy() {
        return legacy_device(kit, p, &kit.old, k, o, z, v, hot, angle);
    }
    let a = angle.to_radians();
    let rot = emath::Rot2::from_angle(a);
    let at = |x, y| o + rot * (vec2(x, y) * z);
    let draw = |key, scale, angle, color| kit.draw(p, key, o, z * scale, angle, color);
    let white = Color32::WHITE;
    let press = |name, down| {
        draw(
            name,
            if down { 0.89 } else { 1. },
            0.,
            if down { Color32::from_gray(171) } else { white },
        );
    };
    if !matches!(k, "pot" | "adc") {
        kit.draw(
            p,
            "shade",
            o + vec2(1.8, 4.) * z,
            z * if output(k) { 0.77 } else { 0.94 },
            0.,
            Color32::from_black_alpha(124),
        );
    }
    match k {
        "pot" | "adc" => {
            draw("mount", 1., a, white);
            knob(p, kit, o, 37. * z, v, TEAL, hot, true);
        }
        "encoder" => {
            draw("mount", 1., a, white);
            draw("encoder", 1., 0., white);
            press("push", held);
            for i in 0..24 {
                let u = Vec2::angled((i - 6) as f32 * std::f32::consts::TAU / 24.);
                let active = i == (v as i32).rem_euclid(24);
                line(
                    p,
                    o + u * 39. * z,
                    o + u * (if active { 46. } else { 43. }) * z,
                    1.8 * z,
                    if active { VIOLET } else { FAINT },
                );
            }
            if held || hot {
                p.circle_stroke(o, 16. * z, (1.4 * z, VIOLET));
            }
        }
        "button" if variant == "Footswitch" => press("footswitch", v > 0.),
        "button" => {
            draw("button", 1., a, white);
            press(if variant == "Blue" { "azure" } else { "cap" }, v > 0.);
        }
        "toggle" | "input" => {
            draw("toggle", 1., a, white);
            // Ground the moving handle on its fixed bushing.
            let offset = vec2(1.8, 3.2) * z;
            let tip = at(0., 25. * (1. - 2. * v));
            for (radius, alpha) in [(9., 46), (6.3, 70)] {
                line(
                    p,
                    o + offset,
                    tip + offset,
                    radius * z * 2.,
                    Color32::from_black_alpha(alpha),
                );
            }
            // Prepare both endpoints on first use. No texture decode on switching.
            for (name, t) in [("lever-off", 1. - v), ("lever-on", v)] {
                draw(name, 1., a, white.gamma_multiply(t.clamp(0., 1.)));
            }
        }
        "expression" => {
            if variant == "Slider" {
                line(p, at(0., 35.), at(0., -35.), 11. * z, BG);
                line(p, at(0., 35.), at(0., 35. - 70. * v), 4. * z, BLUE);
                line(
                    p,
                    at(-14., 35. - 70. * v),
                    at(14., 35. - 70. * v),
                    9. * z,
                    FG,
                );
                line(p, at(0., 0.), at(side * 20., 0.), 3. * z, DIM);
            } else {
                draw("expression", 1., a, white);
                let y = 37. - 74. * v;
                line(p, at(-11., y), at(11., y), 3.8 * z, BG);
                line(p, at(-10., y), at(10., y), 2. * z, BLUE);
            }
        }
        _ => {
            draw("led", 1., 0., white);
            let color = match variant {
                "Amber" => rgb(0xffb546),
                "Blue" => rgb(0x589bff),
                _ => rgb(0x4af397),
            };
            // Additive light through the lens keeps its surface reflections.
            let power = v.clamp(0., 1.);
            let light = Color32::from_rgb_additive(color.r(), color.g(), color.b());
            draw("emission", 1., 0., light.gamma_multiply(power * 0.73));
            if power > 0. {
                kit.draw(
                    p,
                    "emission",
                    o + vec2(-3., -1.) * z,
                    z * 0.48,
                    0.,
                    Color32::from_rgb_additive(124, 115, 97).gamma_multiply(power * 0.72),
                );
            }
        }
    }
}

pub fn output_label(state: &Value) -> String {
    if let Some(duty) = state["duty"].as_f64() {
        format!("{:.1} %", 100. * duty)
    } else {
        txt(&state["value"])
    }
}
