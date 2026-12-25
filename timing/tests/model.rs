use seed_timing::{
    architecture::Profile,
    cache::Cache,
    memory::{attributes, region, Memory},
    pipeline::{rule, Score},
    trace::Op,
};
use serde_json::json;
fn op(k: &str, a: &str, b: &str) -> Op {
    Op {
        pc: 0,
        size: 2,
        op: "add".into(),
        code: 0,
        args: String::new(),
        kind: k.into(),
        read: vec![a.into()],
        write: vec![b.into()],
    }
}
#[test]
fn cold_repeat_and_dirty_conflict() {
    let mut c = Cache::new(128, 4, false);
    for x in 0..4 {
        assert!(c.line(x * 4096, true, true, true).fill)
    }
    assert!(!c.line(4, false, true, true).fill);
    assert_eq!(c.line(16384, false, true, true).victim, Some(4096));
    assert_eq!(
        (c.stats.writebacks, c.stats.hits, c.stats.misses),
        (1, 1, 5)
    );
    assert_eq!(c.maintain(Some(8), true, true), vec![0]);
    assert!(!c.contains(0));
    assert!(c.contains(8192));
}
#[test]
fn policies() {
    let mut c = Cache::new(128, 4, true);
    for x in 0..4 {
        c.line(x * 4096, true, true, true);
    }
    c.line(1, false, true, true);
    assert_eq!(c.line(16384, false, true, true).victim, Some(0));
    let mut w = Cache::new(128, 4, false);
    assert!(w.line(0, true, false, false).forward);
    assert!(!w.contains(0));
    w.line(0, false, false, false);
    assert!(w.line(0, true, false, false).forward);
    assert!(w.maintain(None, true, true).is_empty());
}
#[test]
fn geometry_and_attributes() {
    let mut p = Profile::default();
    assert_eq!(attributes(0x30000010, &p), (false, false, false));
    assert_eq!(attributes(0x30008000, &p), (true, true, true));
    assert_eq!(attributes(0xc0000000, &p), (true, true, false));
    p.mpu = "background".into();
    assert!(!attributes(0xc0000000, &p).0);
    p.d_sets = 256;
    assert!(p.check().is_err());
    assert_eq!(region(0x30020000), "SRAM2");
    assert_eq!(region(0x20020000), "Other");
}
#[test]
fn splits_and_maintenance() {
    let p = Profile::default();
    let h = json!({});
    let c = json!({"core_hz":400000000,"hclk_hz":200000000,"qspi_div":2,"refresh_count":2054});
    let mut m = Memory::new(&p, &h, &c);
    m.access(0x2400001e, 4, true, false, 0);
    assert_eq!(m.d.stats.fills, 2);
    m.maintenance(0xe000ef70, 0x24000000, 0);
    assert_eq!(m.d.stats.writebacks, 1);
    assert!(m.d.contains(0x24000020));
    m.access(0x30000000, 4, true, false, 0);
    assert_eq!(m.d.stats.bypass, 1);
    m.access(0x90000000, 4, false, true, 0);
    assert_eq!(m.paths["I/QSPI"].service, 344);
    m.maintenance(0xe000ef50, 0, 0);
    assert!(!m.i.contains(0x90000000));
}
#[test]
fn rows_and_turns() {
    let p = Profile::default();
    let h = json!({});
    let c = json!({"core_hz":400000000,"hclk_hz":200000000,"qspi_div":2,"refresh_count":2054});
    let mut m = Memory::new(&p, &h, &c);
    for a in [0xc0000000, 0xc0000004, 0xc0000800, 0xc1000800] {
        m.bus("D", a, 4, false, 0);
    }
    assert_eq!(
        (m.external.closed, m.external.hits, m.external.conflicts),
        (2, 1, 1)
    );
    m.bus("D", 0xc0000804, 4, true, 0);
    assert_eq!(m.external.changes, 1);
}
#[test]
fn overlap() {
    let p = Profile::default();
    let mut a = Score::default();
    let mut b = Score::default();
    for i in 0..4 {
        a.step(&op("float", "s0", "s0"), &p, 0, 0);
        b.step(&op("float", "s1", &format!("s{}", i + 4)), &p, 0, 0);
    }
    assert_eq!((a.cycles, b.cycles), (12, 6));
    assert_eq!(a.dependency, 6);
    let mut pair = Score::default();
    pair.step(&op("integer", "r1", "r2"), &p, 0, 0);
    pair.step(&op("integer", "r3", "r4"), &p, 0, 0);
    assert_eq!(pair.pairs, 1);
    pair.step(&op("unknown", "x", "y"), &p, 0, 0);
    assert_eq!(pair.unknown, 1);
    assert_eq!(pair.cycles, 2);
}
#[test]
fn divide_priors() {
    let d = op("divide", "r0", "r1");
    assert_eq!(rule(&d, false).unwrap().1, 4);
    assert_eq!(rule(&d, true).unwrap().1, 7);
    let mut s = Score::default();
    let p = Profile::default();
    s.step(&op("load", "r0", "r1"), &p, 0, 6);
    s.step(&op("integer", "r1", "r2"), &p, 0, 0);
    assert_eq!(s.cycles, 10);
}
