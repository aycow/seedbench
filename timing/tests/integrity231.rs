use seed_timing::{
    integrity::{DeviceService, Effect::*, TransferDigest, Validation},
    trace::{Event, Op},
};

fn op(m: &str, k: &str, args: &str) -> Op {
    Op {
        pc: 0x8000100,
        size: 4,
        op: m.into(),
        kind: k.into(),
        code: 0,
        args: args.into(),
        read: vec![],
        write: vec![],
    }
}
fn beat(store: bool, width: u32) -> Event {
    Event(22 + store as u32, 0x8000100, 0x24001000, width, 0)
}
#[test]
fn mandatory_optional_and_forbidden_memory_effects() {
    for (instruction, write, width, n) in [
        (op("ldr.w", "load", "r0,[r1]"), false, 4, 1),
        (op("ldr", "return", "pc,[r1]"), false, 4, 1),
        (op("strb", "store", "r0,[r1]"), true, 1, 1),
        (op("push", "stack", "{r1, r3, lr}"), true, 4, 3),
        (op("pop", "return", "{r3, pc}"), false, 4, 2),
        (op("stmdb", "multiple", "r0!, {r1, r2}"), true, 4, 2),
        (op("ldm", "multiple", "r0!, {r1, r2}"), false, 4, 2),
        (op("vpush", "stack", "{d9, d10}"), true, 4, 4),
        (op("vldr", "load", "d1, [pc]"), false, 4, 2),
        (op("ldrexh", "exclusive", "r3, [r4]"), false, 2, 1),
        (op("tbb", "branch", "[r1, r2]"), false, 1, 1),
    ] {
        let events = vec![beat(write, width); n];
        for effect in [Unconditional, Passed] {
            let mut v = Validation::default();
            v.check(&instruction, effect, &events).unwrap();
            assert_eq!(v.confirmed, 1);
            v.check(&instruction, effect, &[]).unwrap();
            v.boundary("missing");
            assert_eq!(v.missing, 1);
            assert!(v.invalid());
            assert!(Validation::default()
                .check(&instruction, effect, &[beat(!write, width)])
                .is_err());
            assert!(Validation::default()
                .check(&instruction, effect, &vec![beat(write, width); n + 1])
                .is_err());
        }
        let mut v = Validation::default();
        v.check(&instruction, Unresolved, &[]).unwrap();
        v.check(&instruction, Unresolved, &events).unwrap();
        v.check(&instruction, Failed, &[]).unwrap();
        assert_eq!(v.unresolved, 2);
        assert!(!v.invalid());
        assert!(v.check(&instruction, Failed, &events).is_err());
    }
}

#[test]
fn preserve_partial_execution_and_limit_diagnostics() {
    let mut v = Validation::default();
    for end in ["fault", "interrupt", "capture", "missing"] {
        v.check(
            &op("stm", "multiple", "r0!, {r1,r2,r3}"),
            Passed,
            &[beat(true, 4)],
        )
        .unwrap();
        v.boundary(end);
    }
    assert_eq!(
        (
            v.fault_boundary,
            v.interrupt_boundary,
            v.capture_boundary,
            v.missing
        ),
        (1, 1, 1, 1)
    );
    assert_eq!(v.partial_beats, 4);
    assert!(v.invalid());
    for _ in 0..200 {
        v.check(&op("ldr", "load", "r1,[r2]"), Passed, &[]).unwrap();
    }
    assert_eq!(v.diagnostics.len(), 32);
}

#[test]
fn exclusive_compare_is_not_a_write() {
    let mut v = Validation::default();
    let opx = op("strex", "exclusive", "r0,r1,[r2]");
    let r = beat(false, 4);
    let w = beat(true, 4);
    for events in [&[r, w][..], &[w], &[r], &[]] {
        v.check(&opx, Passed, events).unwrap();
    }
    assert_eq!(
        (v.exclusive_no_store, v.exclusive_compare_reads, v.confirmed),
        (2, 2, 2)
    );
    assert!(!v.invalid());
    assert!(v.check(&opx, Failed, &[r, w]).is_err());
    assert!(v.check(&opx, Passed, &[r, r]).is_err());
    assert!(v.check(&opx, Passed, &[r, Event(23, 0, 0, 4, 0)]).is_err());
    assert!(v
        .check(&op("clrex", "exclusive", ""), Unconditional, &[w])
        .is_err());
}

#[test]
fn bus_demand_is_distinct_from_device_response() {
    let mut d = DeviceService::default();
    assert_eq!(
        d.charge("D", 0x40020010, 4, false, 1, 400, 200, Some(100)),
        Some(2)
    );
    assert_eq!(
        d.charge("D", 0x40000004, 4, false, 1, 400, 200, Some(100)),
        None
    );
    d.callback = true;
    assert_eq!(
        d.charge("DMA1", 0x40015820, 4, true, 1, 400, 200, Some(100)),
        Some(8)
    );
    assert_eq!(
        d.charge("DMA1", 0x40015820, 4, true, 1, 400, 200, None),
        None
    );
    assert_eq!(d.charge("D", 0xe000ed14, 4, true, 1, 400, 200, None), None);
    assert_eq!(
        (
            d.total_unknown,
            d.cpu_unknown,
            d.callback_dma_unknown,
            d.callback_cpu_unknown,
            d.outside_callback_unknown
        ),
        (5, 3, 2, 1, 2)
    );
    assert!(d.possible_overlap);
    assert_eq!(d.minimum_bus_ticks, 10);
    assert!(d.by_path.values().all(|x| x.response_ticks.is_none()));
    assert_eq!(d.by_path["D/PPB/assumed"].scenario_ticks, Some(1));
    assert_eq!(d.by_path["D/MMIO/unpriced"].scenario_ticks, None);
}

#[test]
fn dma_digest_binds_tail_and_residual() {
    let mut a = TransferDigest::default();
    let mut b = TransferDigest::default();
    for n in 0..65 {
        let remaining = 64 - n % 64;
        for (i, ctx) in [&mut a, &mut b].into_iter().enumerate() {
            let mem = 0x20000000 + 4 * (n % 64) + if n == 64 { i as u32 * 4 } else { 0 };
            ctx.record(
                1,
                64,
                64,
                if remaining == 1 { 64 } else { remaining - 1 },
                256,
                mem,
                0x40015820,
                4,
            )
            .unwrap();
        }
    }
    assert_ne!(a.finish()["sha256"], b.finish()["sha256"]);
    assert!(TransferDigest::default()
        .record(0, 2, 2, 2, 256, 0, 0, 4)
        .is_err());
}
