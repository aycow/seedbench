use seed_timing::{
    architecture::Profile, bus::Fabric, cache::Cache, distribution, memory::region, mpu::Mpu,
    pipeline::Score, predicate::holds, trace::Op,
};
use serde_json::{json, Value};
fn main() {
    let input: Value = serde_json::from_reader(std::io::stdin()).unwrap();
    let mut cache = Vec::new();
    for fifo in [false, true] {
        let mut c = Cache::new(128, 4, fifo);
        let mut outputs = vec![];
        for r in input["access"].as_array().unwrap() {
            let a = r[0].as_u64().unwrap() as u32;
            let x = c.line(a, r[1] == true, true, true);
            outputs.push(json!([
                x.fill,
                x.victim,
                c.stats.hits,
                c.stats.writebacks,
                c.stats.conflict_candidates,
                c.stats.capacity_or_policy
            ]));
        }
        cache.push(outputs);
    }
    let mut m = Mpu::default();
    let mut ap = vec![];
    for r in input["writes"].as_array().unwrap() {
        m.write(r[0].as_u64().unwrap() as u32, r[1].as_u64().unwrap() as u32);
    }
    for a in input["addresses"].as_array().unwrap() {
        let x = a.as_u64().unwrap() as u32;
        ap.push(json!([region(x), m.resolve(x).map(|s| s.number)]));
    }
    let mut b = Fabric::default();
    let mut waits = vec![];
    for r in input["requests"].as_array().unwrap() {
        waits.push(b.transfer(
            "shared",
            if r[0] == 1 { "DMA1" } else { "D" },
            if r[1] == 1 { "Flash" } else { "AXI" },
            0,
            4,
            32,
            false,
            r[2].as_u64().unwrap(),
            r[3].as_u64().unwrap(),
        ));
    }
    let mut states = vec![];
    let mut pipe = Score::default();
    let p = Profile::default();
    for r in input["fp"].as_array().unwrap() {
        let op = Op {
            pc: 0,
            size: 4,
            op: "vmul.f32".into(),
            code: 0,
            args: "".into(),
            kind: "fmul".into(),
            read: vec![format!("s{}", r[0])],
            write: vec![format!("s{}", r[1])],
        };
        pipe.step(&op, &p, 0, 0);
        states.push(pipe.cycles);
    }
    let conditions: Vec<_> = (0..16)
        .flat_map(|f| (0..15).map(move |cond| holds(cond, f << 28)))
        .collect();
    let stats: Vec<_> = input["stats"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| distribution(&serde_json::from_value::<Vec<u64>>(s.clone()).unwrap()))
        .collect();
    println!(
        "{}",
        json!({"cache":cache,"predicates":conditions,"mpu":ap,"waits":waits,"fp":states,"stats":stats})
    );
}
