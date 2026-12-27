use super::*;
pub const fn rgb(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
pub const FAINT: Color32 = rgb(0x7e8a96);
pub const STRONG: Color32 = rgb(0x39414a);
pub const OK: Color32 = rgb(0x6edb91);
pub const CANVAS: Color32 = rgb(0x121519);
pub const BG: Color32 = rgb(0x101215);
pub const BAR: Color32 = rgb(0x191d22);
pub const EDGE: Color32 = rgb(0x2a3037);
pub const SOFT: Color32 = rgb(0x22272d);
pub const FG: Color32 = rgb(0xe6ebef);
pub const DIM: Color32 = rgb(0xa4afba);
pub const TEAL: Color32 = rgb(0x53d5c2);
pub const BLUE: Color32 = rgb(0x71aef5);
pub const GOLD: Color32 = rgb(0xe9b866);
pub const RED: Color32 = rgb(0xed7378);
pub const VIOLET: Color32 = rgb(0xae91ea);
pub const LEFT: Align2 = Align2::LEFT_CENTER;
pub const MID: Align2 = Align2::CENTER_CENTER;
pub const RIGHT: Align2 = Align2::RIGHT_CENTER;
pub fn theme(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    #[cfg(windows)]
    if let Ok(b) = std::fs::read(
        std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default())
            .join("Fonts/segoeui.ttf"),
    ) {
        fonts
            .font_data
            .insert("system".into(), FontData::from_owned(b).into());
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "system".into());
    }
    if let Ok(b) = std::fs::read(".deps/JetBrainsMono-Regular.ttf") {
        fonts
            .font_data
            .insert("jb".into(), FontData::from_owned(b).into());
        fonts
            .families
            .get_mut(&FontFamily::Monospace)
            .unwrap()
            .insert(0, "jb".into());
    }
    ctx.set_fonts(fonts);
    let mut s = Style::default();
    let v = &mut s.visuals;
    *v = Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = BAR;
    v.extreme_bg_color = BG;
    v.override_text_color = Some(FG);
    v.selection.bg_fill = rgb(0x27514e);
    v.selection.stroke = Stroke::new(1.0f32, TEAL);
    v.hyperlink_color = TEAL;
    for (w, c) in [
        (&mut v.widgets.noninteractive, BAR),
        (&mut v.widgets.inactive, SOFT),
        (&mut v.widgets.hovered, rgb(0x333d47)),
        (&mut v.widgets.active, rgb(0x285251)),
        (&mut v.widgets.open, rgb(0x244442)),
    ] {
        w.bg_fill = c;
        w.weak_bg_fill = c;
        w.bg_stroke = Stroke::NONE;
        w.fg_stroke = Stroke::new(1.0f32, FG);
        w.corner_radius = CornerRadius::same(5);
        w.expansion = 0.;
    }
    s.text_styles
        .insert(TextStyle::Body, FontId::proportional(14.));
    s.text_styles
        .insert(TextStyle::Button, FontId::proportional(14.));
    s.text_styles
        .insert(TextStyle::Monospace, FontId::monospace(13.));
    s.text_styles
        .insert(TextStyle::Heading, FontId::proportional(19.));
    s.spacing.item_spacing = vec2(8., 6.);
    s.spacing.interact_size.y = 29.;
    s.spacing.button_padding = vec2(11., 4.);
    s.spacing.combo_width = 90.;
    s.spacing.slider_width = 128.;
    s.spacing.scroll = style::ScrollStyle::thin();
    s.animation_time = 0.11;
    ctx.set_theme(Theme::Dark);
    ctx.set_style_of(Theme::Light, s.clone());
    ctx.set_style_of(Theme::Dark, s)
}
// Zoom is continuous but glyph raster sizes must not be. Bound the set of
// atlas keys generated while scrubbing the view; positions remain subpixel.
pub fn label(p: &Painter, o: Pos2, a: Align2, t: impl ToString, h: f32, c: Color32) {
    p.text(
        o,
        a,
        t.to_string(),
        FontId::proportional(h.round().max(5.)),
        c,
    );
}
pub fn mono(p: &Painter, o: Pos2, a: Align2, t: impl ToString, h: f32, c: Color32) {
    p.text(o, a, t.to_string(), FontId::monospace(h.round().max(5.)), c);
}
pub fn section(ui: &mut Ui, s: &str) {
    ui.add_space(6.);
    ui.label(
        RichText::new(s.to_uppercase())
            .color(DIM)
            .size(11.5)
            .strong()
            .extra_letter_spacing(1.1),
    );
    ui.add_space(2.);
}
pub fn line(p: &Painter, a: Pos2, b: Pos2, w: f32, c: Color32) {
    p.line_segment([a, b], Stroke::new(w, c));
}
pub fn fill(p: &Painter, r: Rect, rad: u8, c: Color32) {
    p.rect_filled(r, rad, c);
}
pub fn border(p: &Painter, r: Rect, rad: u8, c: Color32) {
    p.rect_stroke(r, rad, (1., c), StrokeKind::Inside);
}
pub fn dot(p: &Painter, o: Pos2, r: f32, c: Color32) {
    p.circle_filled(o, r, c);
}
pub fn action(ui: &mut Ui, t: &str, primary: bool) -> Response {
    ui.add(
        Button::new(
            RichText::new(t)
                .strong()
                .color(if primary { BG } else { FG }),
        )
        .fill(if primary { TEAL } else { SOFT })
        .stroke(Stroke::NONE),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}
pub fn pill(ui: &mut Ui, t: &str, active: bool) -> Response {
    ui.add(
        Button::new(RichText::new(t).color(if active { TEAL } else { DIM }))
            .fill(if active {
                rgb(0x203c3b)
            } else {
                Color32::TRANSPARENT
            })
            .stroke(Stroke::NONE),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}
pub fn glyph(p: &Painter, o: Pos2, k: usize, c: Color32) {
    let l = |x, y, u, v| line(p, o + vec2(x, y), o + vec2(u, v), 1.6, c);
    match k {
        0 => {
            for i in -2..=2 {
                let h = [3., 6., 9., 4., 2.][(i + 2) as usize];
                l(i as f32 * 3.5, -h, i as f32 * 3.5, h)
            }
        }
        1 => {
            for (x, y) in [(-5., -5.), (4., -5.), (-5., 4.), (4., 4.)] {
                border(
                    p,
                    Rect::from_center_size(o + vec2(x, y), vec2(6., 6.)),
                    2,
                    c,
                )
            }
        }
        2 => {
            for i in -2..=2 {
                let h = [2., 8., 4., 6., 2.][(i + 2) as usize];
                l(i as f32 * 3.4, -h, i as f32 * 3.4, h)
            }
        }
        3 => {
            l(-8., 6., -3., -2.);
            l(-3., -2., 1., 2.);
            l(1., 2., 8., -7.)
        }
        4 => {
            border(p, Rect::from_center_size(o, vec2(16., 10.)), 2, c);
            for j in [-5., 0., 5.] {
                l(j, 5., j, 8.);
                l(j, -5., j, -8.)
            }
        }
        5 => {
            l(-7., -6., -1., 0.);
            l(-1., 0., -7., 6.);
            l(0., 6., 7., 6.)
        }
        6 => {
            p.add(Shape::convex_polygon(
                vec![o + vec2(-5., -7.), o + vec2(7., 0.), o + vec2(-5., 7.)],
                c,
                Stroke::NONE,
            ));
        }
        7 => fill(p, Rect::from_center_size(o, Vec2::splat(11.)), 2, c),
        8 => {
            l(-4., -6., -4., 6.);
            l(3., -6., 3., 6.)
        }
        9 => {
            l(-8., 0., 8., 0.);
            l(0., -8., 0., 8.)
        }
        10 => {
            l(-6., -6., 6., 6.);
            l(6., -6., -6., 6.)
        }
        11 => {
            p.circle_stroke(o, 6., (1.5, c));
            dot(p, o, 2., c);
        }
        12 => {
            l(-7., -5., 6., -5.);
            l(-5., -2., -4., 7.);
            l(5., -2., 4., 7.);
            l(-4., 7., 4., 7.);
            l(-2., -8., 2., -8.)
        }
        13 => {
            l(-7., 6., 4., -5.);
            l(-5., 8., 6., -3.);
            l(6., -7., 8., -5.)
        }
        14 => {
            border(
                p,
                Rect::from_center_size(o + vec2(-2., -2.), Vec2::splat(10.)),
                1,
                c,
            );
            border(
                p,
                Rect::from_center_size(o + vec2(2., 2.), Vec2::splat(10.)),
                1,
                c,
            )
        }
        16 => {
            for y in [-6., 0., 6.] {
                let x = if y == 0. { 4. } else { -3. };
                l(-8., y, x - 2., y);
                l(x + 2., y, 8., y);
                p.circle_stroke(o + vec2(x, y), 2., (1.6, c));
            }
        }
        17 => {
            l(-6., -8., -5., 6.);
            l(-6., -8., 6., 0.);
            l(6., 0., 1., 1.);
            l(1., 1., 5., 7.);
            l(-5., 6., -1., 2.);
            l(-1., 2., 3., 8.)
        }
        18 => {
            for (x, y) in [(-5., -4.), (-1.6, -8.), (1.8, -7.), (5.2, -5.)] {
                l(x, y, x, 1.)
            }
            l(-5., 1., -8., -1.);
            l(-8., -1., -3., 7.);
            l(-3., 7., 4., 7.);
            l(4., 7., 6., 2.)
        }
        19 => {
            for (x, y) in [(-6., 5.), (6., -5.)] {
                p.circle_stroke(o + vec2(x, y), 2.3, (1.6, c));
            }
            l(-4., 5., 0., 5.);
            l(0., 5., 0., -5.);
            l(0., -5., 4., -5.)
        }
        20 => {
            for d in [-1., 1.] {
                l(d * 8., 0., 0., 0.);
                l(0., d * 8., 0., 0.);
                for s in [-1., 1.] {
                    l(d * 8., 0., d * 5., s * 3.);
                    l(0., d * 8., s * 3., d * 5.)
                }
            }
        }
        21 | 22 => {
            let s = if k == 21 { 1. } else { -1. };
            l(-7. * s, -3., 4. * s, -3.);
            l(-7. * s, -3., -3. * s, -7.);
            l(-7. * s, -3., -3. * s, 1.);
            l(4. * s, -3., 7. * s, 0.);
            l(7. * s, 0., 7. * s, 3.);
            l(7. * s, 3., 4. * s, 6.);
            l(4. * s, 6., 0., 6.)
        }
        23 => {
            for d in [-1., 1.] {
                for e in [-1., 1.] {
                    l(d * 7., e * 7., d * 7., e * 3.);
                    l(d * 7., e * 7., d * 3., e * 7.)
                }
            }
        }
        24 => {
            for x in [-6., 0., 6.] {
                for y in [-6., 0., 6.] {
                    dot(p, o + vec2(x, y), 1.4, c)
                }
            }
        }
        25 => {
            l(-8., -2., -5., -2.);
            l(-5., -2., -1., -6.);
            l(-1., -6., -1., 6.);
            l(-1., 6., -5., 2.);
            l(-5., 2., -8., 2.);
            l(-8., 2., -8., -2.);
            l(3., -2., 8., 3.);
            l(3., 3., 8., -2.)
        }
        26 => l(-5., 0., 5., 0.),
        27 => {
            l(-5., -7., 5., -7.);
            l(-3., -7., -4., 1.);
            l(3., -7., 4., 1.);
            l(-6., 1., 6., 1.);
            l(0., 1., 0., 8.)
        }
        28 => {
            for y in [-5., 0., 5.] {
                l(-7., y, 7., y)
            }
        }
        29 => {
            border(p, Rect::from_center_size(o, vec2(16., 12.)), 2, c);
            l(-3., -5., -3., 5.)
        }
        30 => {
            l(-6., -4., 6., -4.);
            l(-6., 4., 6., 4.);
            l(-2., -8., -2., 0.);
            l(2., 0., 2., 8.)
        }
        _ => {
            p.circle_stroke(o, 7., (1.5, c));
            l(-7., -2., -7., -8.);
            l(-7., -2., -1., -2.)
        }
    }
}
pub fn tool(ui: &mut Ui, k: usize, t: &str, tip: &str, selected: bool, nav: bool) -> Response {
    let w = if t.is_empty() {
        32.
    } else {
        42. + ui
            .painter()
            .layout_no_wrap(t.to_string(), FontId::proportional(14.), FG)
            .size()
            .x
    };
    let (r, resp) = ui.allocate_exact_size(vec2(w, if nav { 38. } else { 31. }), Sense::click());
    let p = ui.painter();
    let hot = resp.hovered();
    let c = if selected {
        if nav {
            TEAL
        } else {
            BG
        }
    } else if hot {
        FG
    } else {
        DIM
    };
    if selected && !nav {
        fill(p, r, 6, TEAL)
    } else if hot {
        fill(p, r.shrink(2.), 5, EDGE)
    }
    if selected && nav {
        line(p, r.left_bottom(), r.right_bottom(), 2., TEAL)
    }
    glyph(p, r.left_center() + vec2(16., 0.), k, c);
    label(p, r.left_center() + vec2(32., 0.), LEFT, t, 14., c);
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, tip));
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tip)
}
pub fn bar(p: &Painter, r: Rect, v: f32, c: Color32) {
    fill(p, r, 3, EDGE);
    if v > 0. {
        fill(
            p,
            Rect::from_min_size(r.min, vec2(r.width() * v.min(1.), r.height())),
            3,
            c,
        )
    }
}
pub fn panel() -> Frame {
    Frame::new()
        .fill(BAR)
        .inner_margin(Margin::symmetric(14, 9))
}
pub fn txt(v: &Value) -> String {
    match v {
        Value::Null => "—".into(),
        Value::String(s) => s.to_owned(),
        _ => v.to_string(),
    }
}
pub fn num(v: &Value) -> f32 {
    v.as_f64().unwrap_or(0.) as f32
}
pub fn items(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}
// Use the actual glyph metrics, including fallback fonts and wide characters.
pub fn fitted(p: &Painter, text: &str, font: FontId, width: f32) -> String {
    let measure = |s: &str| p.layout_no_wrap(s.into(), font.clone(), FG).size().x;
    if text.is_empty() || measure(text) <= width {
        return text.to_owned();
    }
    if measure("…") > width {
        return String::new();
    }
    let ends: Vec<_> = text.char_indices().map(|(i, _)| i).collect();
    let n = ends.partition_point(|i| measure(&format!("{}…", &text[..*i])) <= width);
    format!("{}…", &text[..ends[n.saturating_sub(1)]])
}
pub fn row(ui: &mut Ui, k: &str, s: impl ToString, c: Color32) {
    let value = s.to_string();
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 22.), Sense::hover());
    let p = ui.painter();
    let key_font = FontId::proportional(13.);
    let value_font = FontId::monospace(13.);
    let space = (r.width() - 12.).max(0.);
    let vw = p
        .layout_no_wrap(value.clone(), value_font.clone(), c)
        .size()
        .x;
    let key = fitted(p, k, key_font.clone(), (space - vw).max(space * 0.42));
    let kw = p
        .layout_no_wrap(key.clone(), key_font.clone(), DIM)
        .size()
        .x;
    let shown = fitted(p, &value, value_font.clone(), space - kw);
    if key != k || shown != value {
        response.on_hover_text(format!("{k}\n{value}"));
    }
    p.text(r.left_center(), LEFT, key, key_font, DIM);
    p.text(r.right_center(), RIGHT, shown, value_font, c);
}
pub fn bytes(n: f32) -> String {
    if n >= 1048576. {
        format!("{:.2} MiB", n / 1048576.)
    } else if n > 1023. {
        format!("{:.1} KiB", n / 1024.)
    } else {
        format!("{n} B")
    }
}

pub fn icon(ui: &mut Ui, k: usize, t: &str, on: bool, size: f32) -> Response {
    let (r, h) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let f = ui.ctx().animate_bool_with_time(
        h.id,
        h.hovered() || on,
        ui.style().animation_time.min(0.08),
    );
    if f > 0. {
        fill(
            ui.painter(),
            r,
            5,
            if on {
                rgb(0x1c3939)
            } else {
                STRONG.gamma_multiply(f * 0.7)
            },
        )
    }
    glyph(
        ui.painter(),
        r.center(),
        k,
        if on {
            TEAL
        } else if h.hovered() {
            FG
        } else {
            DIM
        },
    );
    h.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, t));
    h.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(t)
}
