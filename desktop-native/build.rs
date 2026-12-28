//! Original orthographic materials. Generate once at build time, no hardware metadata here.
use std::{env, fs, path::Path};
const S: i32 = 2;
struct Art {
    w: i32,
    h: i32,
    buf: Vec<u8>,
    rng: u32,
}
impl Art {
    fn new(w: i32, h: i32) -> Self {
        Self {
            w: w * S,
            h: h * S,
            buf: vec![0; (w * h * 3 * S * S) as usize],
            rng: 5449,
        }
    }
    fn random(&mut self, n: i32) -> i32 {
        self.rng = self.rng.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.rng >> 8) % n as u32) as i32
    }
    fn pixel(&mut self, x: i32, y: i32, c: u32, f: i32) {
        let x = x + self.w / 2;
        let y = y + self.h / 2;
        if x < 0 || x >= self.w || y < 0 || y >= self.h {
            return;
        }
        let i = ((y * self.w + x) * 3) as usize;
        for j in 0..3 {
            self.buf[i + j] = (((c >> (16 - 8 * j)) & 255) as i32 + f).clamp(0, 255) as u8;
        }
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32, light: i32) {
        let w = w * S;
        let h = h * S;
        for j in 0..h {
            for i in 0..w {
                let g = if light == 0 {
                    0
                } else {
                    self.random(7) - 3 + light * (w * h - i * h - j * w) / (w * h)
                };
                self.pixel(x * S + i - w / 2, y * S + j - h / 2, c, g)
            }
        }
    }
    fn disk(&mut self, x: i32, y: i32, r: i32, c: u32) {
        let a = r * S;
        for j in -a..=a {
            for i in -a..=a {
                if i * i + j * j <= a * a {
                    self.pixel(x * S + i, y * S + j, c, -(i + j) * 16 / a)
                }
            }
        }
    }
    fn part(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        self.rect(x + 1, y + 2, w + 2, h + 1, 0x060709, 1);
        self.rect(x, y, w, h, 0x727477, 22);
        self.rect(x, y + 1, w, h - 1, 0x191b1e, 12);
        self.rect(x, y, w - 2, h - 2, c, 19);
    }
    fn passive(&mut self, x: i32, y: i32, v: bool) {
        let (w, h) = if v { (5, 10) } else { (10, 5) };
        self.rect(x + 1, y + 1, w + 2, h + 2, 0x060706, 0);
        self.rect(x, y, w, h, 0xabb1b2, 52);
        let c = if self.random(4) == 0 {
            0x282824
        } else {
            0x97795a
        };
        self.rect(
            x,
            y,
            if v { w } else { w - 4 },
            if v { h - 4 } else { h },
            c,
            35,
        );
    }
    fn chip(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.rect(x, y, w + 4, h + 4, 0xacaea7, 9);
        self.rect(x, y, w + 2, h + 2, 0x151619, 4);
        self.part(x, y, w, h, 0x29292b);
        self.disk(x - w / 2 + 6, y - h / 2 + 6, 2, 0x161717);
    }
    fn paint(&mut self, seed: bool) {
        self.rect(
            0,
            0,
            self.w / S,
            self.h / S,
            if seed { 0x1a1c20 } else { 0x192220 },
            12,
        );
        // Masked traces, doglegs and metallized vias
        for _ in 0..310 {
            let x = self.random(480) - 240;
            let y = self.random(if seed { 124 } else { 244 }) - if seed { 62 } else { 122 };
            let sign = if y > 0 { -1 } else { 1 };
            let dx = if x > 0 { -1 } else { 1 };
            let size = self.random(23) + 6;
            for i in 0..size * S {
                for j in -1..2 {
                    self.pixel(x * S + i * dx, y * S + i * sign + j, 0x252a2b, j * 4);
                    self.pixel(
                        x * S + (size * S + i) * dx,
                        (y + sign * size) * S + j,
                        0x24282a,
                        j * 4,
                    );
                }
            }
            self.disk(x, y, 2, 0x323635);
            self.disk(x, y, 1, 0x090b0b);
        }
        let (mx, my, sx, sy) = if seed {
            (35, 0, -82, 0)
        } else {
            (-40, -4, 123, 26)
        };
        for i in -6..7 {
            for sign in [-1, 1] {
                self.passive(mx + i * 9, my + sign * 58, true);
            }
        }
        for side in [-1, 1] {
            for i in 0..32 {
                self.rect(mx + side * 51, my - 46 + i * 3, 4, 1, 0x858380, 13);
            }
        }
        self.chip(mx, my, 100, 100);
        self.chip(sx, sy, 80, 128);
        if seed {
            self.chip(-207, -20, 52, 52);
            for (x, y) in [
                (-242, -32),
                (-239, 13),
                (-233, 36),
                (-219, 43),
                (-204, 33),
                (-205, 48),
                (-188, 29),
                (-177, 48),
                (-163, -40),
                (-156, -28),
                (-158, 28),
                (-149, 48),
                (-148, -50),
                (-142, -12),
                (-131, 36),
            ] {
                self.passive(x, y, x % 2 == 0);
            }
            for sign in [-1, 1] {
                let y = sign * 30;
                self.part(111, y, 32, 41, 0x626567);
                self.rect(111, y, 26, 35, 0xa7a8a6, 45);
                self.disk(111, y, 12, 0x424547);
                self.disk(110, y - 1, 11, 0xd5d6d2);
                for i in 0..4 {
                    self.passive(137 + i * 10, sign * 52, true);
                }
                self.rect(147, sign * 19, 10, 9, 0xd8d0af, 12);
            }
            for j in 0..7 {
                for i in 0..2 {
                    let x = 162 + 12 * i;
                    let y = -36 + j * 12;
                    self.disk(x, y, 6, 0xc19245);
                    self.disk(x, y, 4, 0x151414);
                }
            }
        } else {
            for sign in [-1, 1] {
                for i in 0..8 {
                    self.passive(mx - 65, my - 46 + i * 14, false);
                    self.passive(mx + 65, my - 46 + i * 14, false);
                    self.passive(sx - 48, sy + sign * (i * 9), true);
                }
            }
            for i in 0..3 {
                self.chip(-174 + i * 17, -79, 25, 30);
                self.passive(-160, 34 + i * 14, true);
            }
            self.part(-150, 0, 32, 21, 0xbaae9d);
            for x in [-235, 235, 165] {
                for y in [-100, 100] {
                    if x == 165 && y > 0 {
                        continue;
                    }
                    let (a, b) = if x < 0 { (27, 64) } else { (64, 27) };
                    self.part(x, y, a, b, 0x131416)
                }
            }
            for j in 0..5 {
                for i in 0..2 {
                    self.disk(-258 + 12 * i, 0 + j * 12, 5, 0xd6ae60);
                    self.disk(-258 + 12 * i, j * 12, 3, 0x101112);
                }
            }
        }
        let u = if seed { 228 } else { 295 };
        for i in -6..=6 {
            self.rect(u - 40, i * 4, 10, 2, 0xbfbfba, 23);
        }
        for s in [-1, 1] {
            for x in [-24, 18] {
                self.rect(u + x, 46 * s, 12, 13, 0x9b9fa1, 56);
                self.disk(u + x, 46 * s, 3, 0x646567);
            }
        }
        for y in -44i32..=44 {
            let m = (y as f32 * 0.135).sin();
            let v = if y.abs() > 39 {
                if y < 0 {
                    221
                } else {
                    73
                }
            } else {
                (166. + m * 15. - y as f32 * 0.8) as u32
            };
            self.rect(u, y, 70, 1, v * 0x010101, 10);
        }
        for s in [-1, 1] {
            for x in [-29, -16] {
                self.rect(u + x, 15 * s, 6, 11, 0x404144, 24);
            }
        }
        self.rect(u + 31, 0, 4, 87, 0xe0e2df, 25);
        self.rect(u + 34, 0, 2, 86, 0x787c80, 15);
    }
}
fn main() {
    println!("cargo:rerun-if-env-changed=DAISY_RC");
    if let Some(rc) = env::var_os("DAISY_RC") {
        println!("cargo:rerun-if-changed=../distribution/daisy.rc");
        println!("cargo:rerun-if-changed=../assets/branding/seedbench.ico");
        let gnu = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu");
        let res = Path::new(&env::var("OUT_DIR").unwrap()).join(if gnu {
            "daisy.o"
        } else {
            "daisy.res"
        });
        if gnu {
            assert!(std::process::Command::new(rc)
                .args([
                    "-I",
                    "../distribution",
                    "-i",
                    "../distribution/daisy.rc",
                    "-O",
                    "coff",
                    "-o"
                ])
                .arg(&res)
                .status()
                .unwrap()
                .success());
        } else {
            assert!(std::process::Command::new(rc)
                .arg("/nologo")
                .arg("/fo")
                .arg(&res)
                .arg("../distribution/daisy.rc")
                .status()
                .unwrap()
                .success());
        }
        println!("cargo:rustc-link-arg={}", res.display());
    }
    println!("cargo:rerun-if-changed=build.rs");
    for (name, w, h) in [("seed", 534, 180), ("dfm", 550, 280)] {
        let mut a = Art::new(w, h);
        a.paint(name == "seed");
        fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join(name), a.buf).unwrap();
    }
}
