use super::*;
pub fn textures(ctx: &Context, legacy: bool) -> Vec<TextureHandle> {
    let mut v: Vec<_> = vec![];
    if legacy {
        v = (0..4).map(|i| material(ctx, i)).collect();
        for (n, size, b) in [
            (
                "seed",
                [1068, 360],
                include_bytes!(concat!(env!("OUT_DIR"), "/seed")).as_slice(),
            ),
            (
                "dfm",
                [1100, 560],
                include_bytes!(concat!(env!("OUT_DIR"), "/dfm")).as_slice(),
            ),
        ] {
            v.push(ctx.load_texture(n, ColorImage::from_rgb(size, b), TextureOptions::LINEAR));
        }
    }
    let mut tile = ColorImage::filled([32, 32], CANVAS);
    for y in 14..18 {
        for x in 14..18 {
            let d = (x as f32 - 15.5).hypot(y as f32 - 15.5);
            tile[(x, y)] = CANVAS.lerp_to_gamma(rgb(0x2e353b), (1.7 - d).clamp(0., 1.));
        }
    }
    v.push(ctx.load_texture(
        "grid",
        tile,
        TextureOptions {
            wrap_mode: TextureWrapMode::Repeat,
            ..TextureOptions::LINEAR
        },
    ));
    v
}
pub fn pcb(p: &Painter, cam: Camera, seed: bool, lit: bool, kit: &Kit) {
    let z = cam.zoom;
    let q = |x, y| cam.at(pos2(x, y));
    let bounds = Rect::from_center_size(
        cam.center,
        if seed {
            vec2(510., 180.)
        } else {
            vec2(550., 280.)
        } * z,
    );
    if !p.clip_rect().intersects(bounds.expand(24. * z)) {
        return;
    }
    // A compact core and weaker penumbra follow the board, never the pointer.
    for (i, opacity) in [59, 42, 29, 19, 11, 6].into_iter().enumerate() {
        fill(
            p,
            bounds.expand(i as f32 * z).translate(vec2(2., 4.5) * z),
            5,
            Color32::from_black_alpha(opacity),
        )
    }
    if !kit.legacy() {
        kit.draw(
            p,
            if seed { "seed3" } else { "seed2-dfm" },
            cam.center,
            z,
            0.,
            Color32::WHITE,
        );
        let led = if seed { q(148., -18.) } else { q(-106., -72.) };
        if lit {
            kit.draw(p, "emission", led, z * 0.42, 0., OK.gamma_multiply(0.5));
        }
        if lit || !seed {
            dot(p, led, 3.25 * z, if lit { OK } else { rgb(0x786947) });
        }
        return;
    }
    let tex = &kit.old;
    fill(p, bounds.translate(vec2(0., 2.) * z), 3, rgb(0x626354));
    fill(p, bounds, 3, rgb(0x14181c));
    if z < 0.45 {
        return;
    }
    let art = Rect::from_center_size(
        cam.center,
        if seed {
            vec2(534., 180.)
        } else {
            vec2(550., 280.)
        } * z,
    );
    let paint = |rect: Rect| {
        p.image(
            tex[if seed { 4 } else { 5 }].id(),
            rect,
            Rect::from_min_max(
                ((rect.min - art.min) / art.size()).to_pos2(),
                ((rect.max - art.min) / art.size()).to_pos2(),
            ),
            Color32::WHITE,
        );
    };
    paint(bounds);
    if seed {
        paint(Rect::from_min_max(q(255., -44.), q(263., 45.)));
    }
    border(p, bounds, 2, rgb(0x494943));
    let silk = rgb(0xdddfd8);
    let ink = rgb(0x919397);
    let (x, y, s, t) = if seed {
        (35., 0., -82., 0.)
    } else {
        (-40., -4., 123., 26.)
    };
    if z >= 0.72 {
        mono(p, q(x, y - 11.), MID, "STM32H750", 8.7 * z, ink);
        mono(p, q(x, y), MID, "ARM  Cortex-M7", 6.5 * z, ink);
        mono(p, q(x, y + 19.), MID, "ST    •   H7", 7. * z, ink);
        mono(p, q(s, t - 6.), MID, "SDRAM", 9. * z, ink);
        mono(p, q(s, t + 7.), MID, "64 MB", 6.3 * z, ink);
        if seed {
            mono(p, q(-207., -20.), MID, "CODEC", 6. * z, ink);
            for (sign, name, led) in [(-1., "BOOT", "USER"), (1., "RESET", "PWR")] {
                mono(p, q(110., sign * 58.), MID, name, 6. * z, silk);
                mono(p, q(145., sign * 8.), MID, led, 5. * z, silk);
            }
            let mut gal = epaint::TextShape::new(
                q(-22., 18.),
                p.layout_no_wrap(
                    "Seed3".into(),
                    FontId::proportional((11. * z).round()),
                    silk,
                ),
                silk,
            );
            gal.angle = -std::f32::consts::FRAC_PI_2;
            p.add(gal);
        } else {
            label(p, q(-45., -96.), MID, "Daisy  Seed2  DFM", 16. * z, silk);
            for (x, y, k) in [
                (-235., -54., "C"),
                (-235., 54., "D"),
                (165., -74., "B"),
                (235., -74., "A"),
                (235., 74., "E"),
            ] {
                mono(p, q(x, y), MID, k, 8. * z, silk);
            }
        }
    }
    let led = if seed { q(148., -18.) } else { q(-106., -72.) };
    if lit {
        dot(p, led, 12. * z, OK.gamma_multiply(0.22));
    }
    dot(p, led, 3.8 * z, if lit { OK } else { rgb(0x575036) });
}
