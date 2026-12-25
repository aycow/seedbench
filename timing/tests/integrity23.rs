use seed_timing::{
    architecture::Profile,
    bus::Fabric,
    cache::Cache,
    distribution,
    mpu::Mpu,
    pipeline::{index, Score},
    predicate::holds,
    trace::Op,
};
#[test]
fn stats() {
    for (a, b, m) in [
        (143038, 144346, 143692.),
        (2486, 3714, 3100.),
        (136353, 144682, 140517.5),
        (786946, 787476, 787211.),
    ] {
        assert_eq!(distribution(&[a, b])["median"], m);
    }
    assert!(distribution(&[]).is_null());
    assert_eq!(distribution(&[1, 2, 3, 4])["p95"], 4);
    assert!(distribution(&[u64::MAX, u64::MAX])["mean"]
        .as_f64()
        .unwrap()
        .is_finite());
    assert_eq!(distribution(&[3, 5])["sd_population"], 1.);
}
#[test]
fn cache_way() {
    let mut c = Cache::new(128, 4, false);
    for i in 0..4 {
        c.line(i * 4096, true, true, true);
    }
    c.line(0, false, true, true);
    for i in 0..4 {
        assert_eq!(c.way(i << 30, true, true), vec![i * 4096]);
    }
    assert!(c.occupancy().iter().all(|x| *x == 0));
    assert_eq!(c.stats.writebacks, 4);
}
#[test]
fn mpu() {
    let mut m = Mpu::default();
    m.write(0xe000ed94, 5);
    for i in 0..2 {
        m.write(0xe000ed98, i);
        m.write(0xe000ed9c, 0x30000000);
        m.write(
            0xe000eda0,
            51118109 | if i == 1 { 1 << 28 | 1 << 8 } else { 0 },
        );
    }
    let r = m.resolve(0x30000000).unwrap();
    assert_eq!(r.number, 0);
    assert!(!r.cacheable);
    assert!(m.resolve(0x30001000).unwrap().xn);
    assert!(m.resolve(0x30008000).is_none());
}
#[test]
fn concurrency() {
    let mut b = Fabric::default();
    assert_eq!(
        b.transfer("shared", "DMA1", "AXI", 0, 4, 32, true, 0, 10),
        0
    );
    assert_eq!(b.transfer("shared", "D", "DTCM", 0, 4, 32, true, 1, 2), 0);
    assert_eq!(b.transfer("shared", "I", "Flash", 0, 4, 32, false, 1, 5), 9);
    assert_eq!(b.links["D1"].last_completion, 15);
}
#[test]
fn conditions_and_aliases() {
    for f in 0..16 {
        for cond in (0..14).step_by(2) {
            assert_ne!(holds(cond, f << 28), holds(cond + 1, f << 28))
        }
    }
    assert_eq!(index("fpscr_nzcv"), index("fpscr"));
    assert_eq!(index("r12"), index("ip"));
}
#[test]
fn forwarding_and_predictor() {
    let mut s = Score::default();
    let mut p = Profile::default();
    let op = Op {
        pc: 0,
        size: 4,
        op: "vseleq.f32".into(),
        code: 0,
        args: "".into(),
        kind: "selectfp".into(),
        read: vec!["s0".into(), "cpsr".into()],
        write: vec!["s0".into()],
    };
    s.step(&op, &p, 0, 0);
    s.step(&op, &p, 0, 0);
    assert_eq!(s.cycles, 6);
    p.predictor = true;
    p.redirect_ticks = Some(2);
    for _ in 0..6 {
        s.branch(2, true, &p)
    }
    s.branch(2, false, &p);
    assert_eq!(s.redirects, 4);
    assert_eq!(s.mispredictions, 2);
}
