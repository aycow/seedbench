//! Routes live in project coordinates. A camera change only replaces the screen mesh.
use super::*;
use std::{
    hash::{Hash, Hasher},
    sync::Arc,
};
#[derive(Default)]
pub struct Cache {
    key: Option<u64>,
    pub wires: Vec<Path>,
    pub builds: usize,
}
pub struct Path {
    pub source: (usize, usize),
    pub points: Vec<Pos2>,
    pub color: Color32,
    pub pad: usize,
    screen: Option<(Pos2, f32, bool, Arc<Mesh>)>,
}
pub fn crosses(a: Pos2, b: Pos2, c: Pos2, d: Pos2) -> bool {
    let f = |x: Pos2, y: Pos2, z: Pos2| (y - x).rot90().dot(z - x);
    f(a, b, c) * f(a, b, d) < 0. && f(c, d, a) * f(c, d, b) < 0.
}
fn cost(path: &[Pos2], boxes: &[Rect], used: &[Vec<Pos2>]) -> f32 {
    let mut cost = 0.;
    for a in path.windows(2) {
        let (x, y) = (a[0], a[1]);
        let n = x.distance(y);
        cost += n;
        if n < 0.01 {
            continue;
        }
        for b in boxes {
            if b.intersects(Rect::from_two_pos(x, y))
                && (1..=10).any(|i| b.contains(x.lerp(y, i as f32 / 10.)))
            {
                cost += 5000.
            }
        }
        for other in used {
            for b in other.windows(2) {
                if crosses(x, y, b[0], b[1]) {
                    cost += 95.;
                } else if Rect::from_two_pos(x, y)
                    .expand(6.)
                    .intersects(Rect::from_two_pos(b[0], b[1]))
                {
                    cost += 45.;
                }
            }
        }
    }
    cost
}
fn smooth(path: &[Pos2]) -> Vec<Pos2> {
    let mut out = vec![path[0]];
    for triple in path.windows(3) {
        let (a, b, c) = (triple[0], triple[1], triple[2]);
        let r = (a.distance(b).min(c.distance(b)) * 0.49).min(40.);
        let u = b + (a - b).normalized() * r;
        let v = b + (c - b).normalized() * r;
        for i in 0..=10 {
            let t = i as f32 / 10.;
            let s = 1. - t;
            // quarter-circle cubic
            out.push(b + (u - b) * (s * s * (s + 1.343 * t)) + (v - b) * (t * t * (t + 1.343 * s)));
        }
    }
    out.push(*path.last().unwrap());
    out
}
pub fn waypoint(t: &std::collections::BTreeMap<String, f32>) -> Option<Pos2> {
    Some(pos2(*t.get("x")?, *t.get("y")?))
}
impl Cache {
    pub fn update(&mut self, p: &Project, pins: &[Pin]) {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        p.board.hash(&mut h);
        pins.len().hash(&mut h);
        for c in &p.parts {
            c.kind.hash(&mut h);
            for x in [c.x, c.y, c.rotation] {
                x.to_bits().hash(&mut h);
            }
            for w in &c.wires {
                (&w.pin, &w.color, w.orthogonal, w.points.len()).hash(&mut h);
                for a in w.points.iter().filter_map(waypoint) {
                    (a.x.to_bits(), a.y.to_bits()).hash(&mut h);
                }
            }
        }
        let key = h.finish();
        if self.key == Some(key) {
            return;
        }
        self.key = Some(key);
        self.builds += 1;
        self.wires.clear();
        let seed = p.board == "seed3";
        let (bw, bh) = if seed { (264., 90.) } else { (275., 140.) };
        let board = Rect::from_center_size(Pos2::ZERO, vec2(bw, bh) * 2.);
        let mut used = vec![];
        for (i, c) in p.parts.iter().enumerate() {
            let mut boxes = vec![board.expand(6.)];
            for (k, d) in p.parts.iter().enumerate() {
                if k != i {
                    boxes.push(Rect::from_center_size(
                        d.position() + vec2(0., 14.),
                        vec2(d.reach() * 2. + 12., 156.),
                    ));
                }
            }
            for (j, w) in c.wires.iter().enumerate() {
                let Some(pad) = pins.iter().position(|pin| pin.matches(&w.pin)) else {
                    continue;
                };
                let a = c.terminal(j);
                let b = pins[pad].xy;
                let dir = c.outward();
                let side = b.y.signum();
                let edge = if !seed && b.x < -200. {
                    vec2(-1., 0.)
                } else {
                    vec2(0., side)
                };
                let exit = a + dir * 15.;
                let port = if edge.x != 0. {
                    pos2(-bw - 18., b.y)
                } else {
                    pos2(b.x, (bh + 18.) * side)
                };
                let mut path = if !w.points.is_empty() {
                    let mut points = vec![a];
                    points.extend(w.points.iter().filter_map(waypoint));
                    points.push(b);
                    points
                } else {
                    let mut best = f32::INFINITY;
                    let mut winner = vec![];
                    for lane in [0., 12., 24., 36., 48., 66., 88.] {
                        let dest = port + edge * lane;
                        let x = c.x.signum() * (bw + 20. + lane * 0.7);
                        let y = side * (bh + 18. + lane);
                        for pair in [
                            vec![pos2(exit.x, dest.y)],
                            vec![pos2(dest.x, exit.y)],
                            vec![pos2(x, exit.y), pos2(x, dest.y)],
                            vec![pos2(exit.x, y), pos2(dest.x, y)],
                        ] {
                            let mut points = vec![a, exit];
                            points.extend(pair);
                            points.push(dest);
                            points.dedup();
                            let mut score = cost(&points, &boxes, &used) + lane * 0.4;
                            for tri in points.windows(3) {
                                if (tri[1] - tri[0])
                                    .normalized()
                                    .dot((tri[2] - tri[1]).normalized())
                                    < -0.5
                                {
                                    score += 900.;
                                }
                            }
                            if score < best {
                                winner = points;
                                best = score
                            }
                        }
                    }
                    winner.push(b);
                    winner
                };
                path.dedup();
                if path.len() < 2 {
                    continue;
                }
                if w.points.is_empty() {
                    let mut n = 1;
                    while n + 1 < path.len() {
                        if (path[n] - path[n - 1])
                            .normalized()
                            .dot((path[n + 1] - path[n]).normalized())
                            > 0.999
                        {
                            path.remove(n);
                        } else {
                            n += 1;
                        }
                    }
                }
                let points = if w.orthogonal || !w.points.is_empty() {
                    path.clone()
                } else {
                    smooth(&path)
                };
                used.push(path);
                self.wires.push(Path {
                    source: (i, j),
                    points,
                    color: Color32::from_hex(&w.color).unwrap_or(TEAL),
                    pad,
                    screen: None,
                });
            }
        }
    }
}
impl Path {
    pub fn hit(&self, pt: Pos2, z: f32) -> bool {
        self.points.windows(2).any(|s| {
            let d = s[1] - s[0];
            pt.distance(s[0] + d * ((pt - s[0]).dot(d) / d.length_sq().max(0.001)).clamp(0., 1.))
                * z
                < 6.
        })
    }
    pub fn paint(&mut self, p: &Painter, cam: Camera, on: bool) {
        if let Some((o, z, b, mesh)) = &self.screen {
            if *o == cam.center && *z == cam.zoom && *b == on {
                p.add(Shape::Mesh(mesh.clone()));
                return;
            }
        }
        let c = self.color;
        let w = (1.66 * cam.zoom).clamp(1.25, 4.5) + if on { 1. } else { 0. };
        let mut m = Mesh::default();
        let bands = [
            (-w - 2., Color32::TRANSPARENT),
            (-w - 0.5, rgb(0x080a0e)),
            (-w + 0.4, c.gamma_multiply(0.9)),
            (-w * 0.38, c.lerp_to_gamma(FG, 0.26)),
            (w * 0.75, c),
            (w + 0.1, rgb(0x0b0e10)),
            (w + 3., Color32::TRANSPARENT),
        ];
        let n = bands.len() as u32;
        m.reserve_vertices(n as usize * self.points.len());
        m.reserve_triangles((n - 1) as usize * 2 * self.points.len());
        for (i, &a) in self.points.iter().enumerate() {
            let prev = self.points[i.saturating_sub(1)];
            let next = self.points.get(i + 1).copied().unwrap_or(a);
            let v = (next - prev).normalized().rot90();
            for (j, (d, col)) in bands.iter().enumerate() {
                let k = m.vertices.len() as u32;
                m.colored_vertex(cam.at(a) + v * *d, *col);
                if i > 0 && j > 0 {
                    m.add_triangle(k - n - 1, k - n, k);
                    m.add_triangle(k - n - 1, k, k - 1);
                }
            }
        }
        let mesh = Arc::new(m);
        p.add(Shape::Mesh(mesh.clone()));
        self.screen = Some((cam.center, cam.zoom, on, mesh));
    }
}
// Stable greedy matching of free slots. Preserve user locks and authored bends.
pub fn arrange(p: &mut Project, pins: &[Pin]) {
    let mut fixed: Vec<(Pos2, f32)> = p
        .parts
        .iter()
        .filter(|c| c.more.get("manual") == Some(&Value::Bool(true)))
        .map(|c| (c.position(), c.reach()))
        .collect();
    let mut segments = vec![];
    let mut ids = (0..p.parts.len()).collect::<Vec<_>>();
    ids.sort_by_key(|&i| {
        (
            std::cmp::Reverse(p.parts[i].wires.len()),
            p.parts[i].kind.clone(),
        )
    });
    let rows = (ids.len().div_ceil(2)).clamp(3, 9);
    for i in ids {
        let c = &mut p.parts[i];
        if c.more.get("manual") == Some(&Value::Bool(true)) {
            continue;
        }
        let targets: Vec<_> = c
            .wires
            .iter()
            .filter_map(|w| pins.iter().find(|a| a.matches(&w.pin)).map(|a| a.xy))
            .collect();
        let mut choice = (f32::INFINITY, c.position());
        for col in 0..8 {
            for side in [-1., 1.] {
                for row in 0..rows {
                    let pos = pos2(
                        side * (398. + col as f32 * 164.),
                        (row as f32 - (rows - 1) as f32 / 2.) * 176.,
                    );
                    if fixed.iter().any(|&(p, w)| {
                        (p.x - pos.x).abs() < w + c.reach() + 26. && (p.y - pos.y).abs() < 165.
                    }) {
                        continue;
                    }
                    let mut cost = pos.distance(Pos2::ZERO) * 0.25
                        + if analog(&c.kind) == (side > 0.) {
                            64.
                        } else {
                            0.
                        };
                    for &target in &targets {
                        cost += pos.distance(target);
                        for &(a, b) in &segments {
                            if crosses(pos, target, a, b) {
                                cost += 140.;
                            }
                        }
                    }
                    if cost < choice.0 {
                        choice = (cost, pos)
                    }
                }
            }
        }
        c.x = choice.1.x;
        c.y = choice.1.y;
        fixed.push((choice.1, c.reach()));
        segments.extend(targets.into_iter().map(|t| (choice.1, t)));
    }
}
