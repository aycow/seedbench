use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
pub const TYPES: [&str; 10] = [
    "pot",
    "expression",
    "adc",
    "button",
    "toggle",
    "encoder",
    "input",
    "led",
    "output",
    "pwm",
];
pub const NAMES: [&str; 10] = [
    "Potentiometer",
    "Expression",
    "ADC source",
    "Push button",
    "Toggle switch",
    "Encoder",
    "Digital input",
    "Status LED",
    "Digital out",
    "PWM monitor",
];
pub const CABLES: [&str; 7] = [
    "#55ddc4", "#70aeff", "#f6b85e", "#c5a0ff", "#ff8179", "#b7dc74", "#f69cc9",
];
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Wire {
    pub pin: String,
    pub color: String,
    #[serde(default)]
    pub orthogonal: bool,
    pub points: Vec<BTreeMap<String, f32>>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Part {
    pub id: String,
    pub label: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub x: f32,
    pub y: f32,
    pub rotation: f32,
    pub value: Value,
    pub initial: Value,
    pub wires: Vec<Wire>,
    #[serde(flatten)]
    pub more: BTreeMap<String, Value>,
}
pub fn analog(k: &str) -> bool {
    TYPES[..3].contains(&k)
}
pub fn output(k: &str) -> bool {
    TYPES[7..].contains(&k)
}
impl Part {
    pub fn new(k: &str, id: &str, label: &str, x: f32, y: f32, pins: &[&str], c: usize) -> Self {
        let v = if analog(k) {
            json!(0.5)
        } else if k == "encoder" {
            json!(0)
        } else {
            json!(false)
        };
        Self {
            id: id.into(),
            kind: k.into(),
            label: label.into(),
            x,
            y,
            rotation: 0.,
            initial: v.clone(),
            value: v,
            wires: (0..if k == "encoder" { 3 } else { 1 })
                .map(|j| Wire {
                    pin: pins.get(j).unwrap_or(&"").to_string(),
                    color: CABLES[(c + j) % 7].into(),
                    orthogonal: false,
                    points: vec![],
                })
                .collect(),
            more: BTreeMap::new(),
        }
    }
    pub fn position(&self) -> Pos2 {
        pos2(self.x, self.y)
    }
    pub fn terminal(&self, j: usize) -> Pos2 {
        self.position()
            + emath::Rot2::from_angle(self.rotation.to_radians())
                * vec2(
                    self.side() * self.reach(),
                    if self.kind == "encoder" {
                        (1. - j as f32) * 20.
                    } else {
                        0.
                    },
                )
    }
    pub fn reach(&self) -> f32 {
        match self.kind.as_str() {
            "encoder" | "pot" | "adc" => 54.,
            "expression" => 36.,
            "button" => 44.,
            "toggle" | "input" => 41.,
            _ => 36.,
        }
    }
    pub fn side(&self) -> f32 {
        if self.x < 0. {
            1.
        } else {
            -1.
        }
    }
    pub fn outward(&self) -> Vec2 {
        emath::Rot2::from_angle(self.rotation.to_radians()) * vec2(self.side(), 0.)
    }
    pub fn v(&self) -> f32 {
        self.value
            .as_f64()
            .unwrap_or(if self.value == true { 1. } else { 0. }) as f32
    }
    pub fn readout(&self) -> String {
        if analog(&self.kind) {
            format!("{:.1} %", 100. * self.v())
        } else if self.kind == "encoder" {
            format!("{} det", self.value)
        } else if self.value == true {
            "On".into()
        } else {
            "Off".into()
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Project {
    pub version: u8,
    pub name: String,
    pub board: String,
    pub firmware: String,
    pub hash: String,
    #[serde(rename = "audioFile")]
    pub audio: String,
    pub grid: bool,
    pub tail: u32,
    pub frames: u32,
    pub blocks: u32,
    pub parts: Vec<Part>,
    pub view: String,
    pub help: String,
    #[serde(default)]
    pub prefs: Value,
}
impl Default for Project {
    fn default() -> Self {
        let mut parts = vec![
            Part::new("pot", "gain", "Gain", -398., 0., &["A0"], 0),
            Part::new("expression", "pedal", "Expression", -398., 176., &["A1"], 1),
            Part::new("toggle", "bypass", "Bypass", 398., 176., &["D0"], 2),
            Part::new("led", "signal", "Signal", -398., -176., &["D5"], 5),
            Part::new(
                "encoder",
                "dial",
                "Encoder",
                398.,
                -176.,
                &["D2", "D3", "D4"],
                3,
            ),
            Part::new("button", "mute", "Mute", 398., 0., &["D1"], 4),
        ];
        parts[1].value = json!(1);
        parts[1].initial = json!(1);
        Self {
            version: 1,
            name: "Gain & bypass".into(),
            board: "seed3".into(),
            firmware: "example:controls".into(),
            hash: String::new(),
            audio: "demo".into(),
            grid: true,
            tail: 96,
            frames: 512,
            blocks: 4,
            parts,
            view: "Functional".into(),
            help: String::new(),
            prefs: json!({}),
        }
    }
}
impl Project {
    pub fn panel(&self) -> Value {
        let mut a = vec![];
        for p in &self.parts {
            if p.wires.iter().any(|w| w.pin.is_empty()) {
                continue;
            }
            let mut v = json!({"type":p.kind,"id":p.id});
            if p.kind == "encoder" {
                for (j, k) in ["a", "b", "push"].iter().enumerate() {
                    v[*k] = json!(p.wires[j].pin)
                }
                v["edge_ms"] = p.more.get("edge").cloned().unwrap_or(json!(3));
            } else {
                v["pin"] = json!(p.wires[0].pin);
                if !output(&p.kind) {
                    v["initial"] = p.value.clone();
                    if let Some(low) = p.more.get("low") {
                        v["active_low"] = low.clone()
                    }
                }
            }
            a.push(v)
        }
        if !a.iter().any(|v| v["pin"] == "LED" || v["id"] == "BoardLED") {
            a.push(json!({"id":"BoardLED","pin":"LED","type":"led"}))
        }
        json!({"version":1,"controls":a})
    }
    pub fn valid(&self, pins: &[Pin]) -> bool {
        self.version == 1
            && matches!(self.board.as_str(), "seed3" | "seed2-dfm")
            && (self.prefs.is_null() || self.prefs.is_object())
            && self.parts.len() <= 64
            && self.tail <= 48000
            && (1..=16).contains(&self.blocks)
            && (64..=4096).contains(&self.frames)
            && self.frames.is_power_of_two()
            && self.parts.iter().enumerate().all(|(i, p)| {
                p.x.is_finite()
                    && p.y.is_finite()
                    && p.rotation.is_finite()
                    && p.x.abs().max(p.y.abs()) < 100000.
                    && p.label.chars().count() <= 48
                    && p.id.len() <= 48
                    && p.id.starts_with(|c: char| c.is_ascii_alphabetic())
                    && p.id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                    && !self.parts[..i].iter().any(|a| a.id == p.id)
                    && TYPES.contains(&p.kind.as_str())
                    && p.wires.len() == if p.kind == "encoder" { 3 } else { 1 }
                    && (if analog(&p.kind) {
                        [&p.value, &p.initial]
                            .iter()
                            .all(|v| v.as_f64().is_some_and(|v| (0.0..=1.0).contains(&v)))
                    } else if p.kind == "encoder" {
                        p.value.is_i64()
                    } else {
                        p.value.is_boolean()
                    })
                    && p.wires.iter().enumerate().all(|(j, w)| {
                        w.points.len() <= 128
                            && w.points.iter().all(|v| {
                                ["x", "y"]
                                    .iter()
                                    .all(|k| v.get(*k).is_some_and(|a| a.abs() < 100000.))
                            })
                            && Color32::from_hex(&w.color).is_ok()
                            && (w.pin.is_empty()
                                || pins.iter().any(|pin| {
                                    pin.matches(&w.pin)
                                        && self.accepts(i, j, pin)
                                        && (!analog(&p.kind) || w.pin == pin.adc)
                                }))
                    })
            })
    }
    pub fn accepts(&self, i: usize, j: usize, pin: &Pin) -> bool {
        let k = &self.parts[i].kind;
        !pin.id.is_empty()
            && (pin.id != "LED" || output(k))
            && (!analog(k) || !pin.adc.is_empty())
            && !self.parts.iter().enumerate().any(|(n, p)| {
                p.wires
                    .iter()
                    .enumerate()
                    .any(|(m, w)| (n, m) != (i, j) && pin.matches(&w.pin))
            })
    }
    pub fn connect(&mut self, i: usize, j: usize, pin: &Pin) -> bool {
        if !self.accepts(i, j, pin) {
            return false;
        }
        let p = &mut self.parts[i];
        p.wires[j].pin = if analog(&p.kind) {
            pin.adc.clone()
        } else {
            pin.id.clone()
        };
        true
    }
}
#[derive(Clone)]
pub struct Pin {
    pub xy: Pos2,
    pub id: String,
    pub adc: String,
    pub pad: String,
    pub desc: String,
}
impl Pin {
    pub fn matches(&self, p: &str) -> bool {
        !p.is_empty() && (p == self.adc || p == self.id)
    }
    pub fn title(&self) -> String {
        format!("{}   {}   {}   {}", self.pad, self.id, self.adc, self.desc)
    }
}
pub fn board_pins(seed: bool, meta: &Value) -> Vec<Pin> {
    let mut pins = vec![];
    let Some(pads) = meta["pads"].as_array() else {
        return pins;
    };
    let mut add = |xy, pad: String, d: Option<usize>, role: &str| {
        let mut pin = Pin {
            xy,
            pad,
            id: String::new(),
            adc: String::new(),
            desc: role.into(),
        };
        if let Some(n) = d {
            pin.id = format!("D{n}");
            pin.desc = format!("P{}", meta["ports"][n].as_str().unwrap_or(""));
            if let Some(a) = meta["analog"]
                .as_array()
                .and_then(|v| v.iter().position(|a| a == n))
            {
                pin.adc = format!("A{a}");
                pin.desc += &format!("  ADC1 CH{}", meta["channels"][a])
            }
            pin.desc += match n {
                7 => "  SPI1 NSS",
                8 => "  SPI1 SCK",
                9 => "  SPI1 MISO",
                10 => "  SPI1 MOSI",
                11 => "  I2C1 SCL",
                12 => "  I2C1 SDA",
                13 => "  USART1 TX",
                14 => "  USART1 RX",
                22 => "  DAC2",
                23 => "  DAC1",
                _ => "",
            };
        }
        pins.push(pin)
    };
    if seed {
        for n in 1..=40 {
            let xy = if n <= 20 {
                pos2((10.5 - n as f32) * 25.4, -76.2)
            } else {
                pos2((n as f32 - 30.5) * 25.4, 76.2)
            };
            let role = match n {
                16 => "IN L",
                17 => "IN R",
                18 => "OUT L",
                19 => "OUT R",
                20 => "AGND",
                21 => "3V3 A",
                38 => "3V3 D",
                39 => "VIN",
                40 => "DGND",
                _ => "",
            };
            add(
                xy,
                n.to_string(),
                if role.is_empty() {
                    Some(if n <= 15 { n - 1 } else { n - 7 })
                } else {
                    None
                },
                role,
            )
        }
    } else {
        for bank in ['A', 'B', 'C', 'D', 'E'] {
            for i in 0..10 {
                let side = matches!(bank, 'C' | 'D');
                let j = (i % 5) as f32 - 2.;
                let r = if i < 5 { -6.35 } else { 6.35 };
                let xy = pos2(
                    if side {
                        -235. - r
                    } else {
                        (if bank == 'B' { 165. } else { 235. }) - j * 12.7
                    },
                    (if matches!(bank, 'D' | 'E') {
                        100.
                    } else {
                        -100.
                    }) + if side { -j * 12.7 } else { r },
                );
                let pad = format!("{bank}{}", i + 1);
                add(
                    xy,
                    pad.clone(),
                    pads.iter().position(|p| p == &pad),
                    if bank == 'A' {
                        [
                            "VIN", "VIN", "3V3 D", "3V3 D", "3V3 A", "GND", "GND", "GND", "GND",
                            "GND",
                        ][i]
                    } else {
                        [
                            "IN L", "IN R", "VCOM", "OUT L-", "OUT L+", "OUT R+", "OUT R-", "", "",
                            "",
                        ][i]
                    },
                )
            }
        }
    }
    pins.push(Pin {
        xy: if seed {
            pos2(148., -18.)
        } else {
            pos2(-106., -72.)
        },
        id: "LED".into(),
        adc: String::new(),
        pad: "LED".into(),
        desc: "PC7  •  onboard".into(),
    });
    pins
}
#[derive(Clone, Copy)]
pub struct Camera {
    pub center: Pos2,
    pub zoom: f32,
}
impl Camera {
    pub fn at(self, p: Pos2) -> Pos2 {
        self.center + p.to_vec2() * self.zoom
    }
    pub fn inverse(self, p: Pos2) -> Pos2 {
        ((p - self.center) / self.zoom).to_pos2()
    }
}
