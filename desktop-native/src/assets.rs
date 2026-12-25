//! One cache per egui context. No global texture IDs or retained decoded pixels.
use super::*;
use serde::Deserialize;
use std::{cell::RefCell, collections::HashMap};

#[derive(Deserialize)]
struct Entry {
    pixels: [usize; 2],
    world: [f32; 2],
    pivot: [f32; 2],
    #[serde(skip)]
    texture: Option<TextureHandle>,
    #[serde(skip)]
    last: u64,
    #[serde(skip)]
    loads: usize,
    #[serde(skip)]
    decode: f64,
    #[serde(skip)]
    enqueue: f64,
}
#[derive(Deserialize)]
struct Catalog {
    assets: HashMap<String, Entry>,
}

fn bytes(key: &str) -> &'static [u8] {
    macro_rules! files {
        ($($name:literal),*) => { match key {
            $($name => include_bytes!(concat!("../assets/hardware/",$name,".webp")),)*
            _ => unreachable!("unknown studio layer {key}")
        }};
    }
    files!(
        "seed3",
        "seed2-dfm",
        "pot",
        "encoder",
        "mount",
        "push",
        "button",
        "cap",
        "azure",
        "toggle",
        "lever-off",
        "lever-on",
        "footswitch",
        "led",
        "emission",
        "expression",
        "shade",
        "lug"
    )
}

pub struct Kit {
    pub brand: TextureHandle,
    pub old: Vec<TextureHandle>,
    catalog: RefCell<Catalog>,
}
impl Kit {
    pub fn new(ctx: &Context) -> Self {
        let legacy = std::env::var_os("DAISY_PROCEDURAL").is_some();
        let old = board::textures(ctx, legacy);
        let catalog = RefCell::new(
            serde_json::from_str(include_str!("../assets/hardware/manifest.json")).unwrap(),
        );
        let image = image::load_from_memory_with_format(
            include_bytes!("../../assets/branding/seedbench-mark.webp"),
            image::ImageFormat::WebP,
        )
        .expect("embedded SeedBench mark")
        .into_rgba8();
        let brand = ctx.load_texture(
            "SeedBench",
            ColorImage::from_rgba_unmultiplied([64, 64], &image),
            TextureOptions::LINEAR,
        );
        Self {
            old,
            catalog,
            brand,
        }
    }
    pub fn legacy(&self) -> bool {
        self.old.len() > 1
    }
    pub fn grid(&self) -> TextureId {
        self.old.last().unwrap().id()
    }
    fn layer(&self, ctx: &Context, key: &str) -> (TextureId, Vec2, Vec2) {
        let mut c = self.catalog.borrow_mut();
        let a = c.assets.get_mut(key).unwrap();
        a.last = ctx.cumulative_frame_nr();
        if a.texture.is_none() {
            let t = Instant::now();
            let img = image::load_from_memory_with_format(bytes(key), image::ImageFormat::WebP)
                .expect("embedded texture")
                .into_rgba8();
            assert_eq!(a.pixels, [img.width() as usize, img.height() as usize]);
            let pixels = ColorImage::from_rgba_unmultiplied(a.pixels, &img);
            drop(img);
            a.decode += t.elapsed().as_secs_f64() * 1000.;
            let t = Instant::now();
            a.texture = Some(ctx.load_texture(key, pixels, TextureOptions::LINEAR));
            a.enqueue += t.elapsed().as_secs_f64() * 1000.;
            a.loads += 1;
        }
        (
            a.texture.as_ref().unwrap().id(),
            a.world.into(),
            a.pivot.into(),
        )
    }
    pub fn sweep(&self, ctx: &Context) {
        let now = ctx.cumulative_frame_nr();
        if now % 64 == 0 {
            for entry in self.catalog.borrow_mut().assets.values_mut() {
                if now.saturating_sub(entry.last) > 600 {
                    entry.texture = None;
                }
            }
        }
    }
    pub fn metrics(&self) -> Value {
        let mut report = json!({"resident":0,"layers":{}});
        let mut resident = 0;
        for (k, e) in &self.catalog.borrow().assets {
            if e.texture.is_some() {
                resident += e.pixels[0] * e.pixels[1] * 4;
            }
            if e.loads > 0 {
                report["layers"][k] = json!({"loads":e.loads,"decodeMs":e.decode,"enqueueMs":e.enqueue,"resident":e.texture.is_some()});
            }
        }
        report["resident"] = json!(resident);
        report
    }
    pub fn draw(&self, p: &Painter, key: &str, anchor: Pos2, z: f32, angle: f32, tint: Color32) {
        let (id, w, pivot) = self.layer(p.ctx(), key);
        let size = w * z;
        let rect = Rect::from_min_size(anchor - size * pivot, size);
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
        if angle == 0. {
            p.image(id, rect, uv, tint);
        } else {
            let mut m = Mesh::with_texture(id);
            m.add_rect_with_uv(rect, uv, tint);
            m.rotate(emath::Rot2::from_angle(angle), anchor);
            p.add(Shape::mesh(m));
        }
    }
}
