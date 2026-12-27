use seed_timing::{analyze, architecture::Profile, ensure, Result};
use serde_json::{json, Value};
use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
};
fn read_bounded(reader: impl Read, limit: u64, message: &str) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    reader.take(limit + 1).read_to_end(&mut bytes)?;
    ensure(bytes.len() as u64 <= limit, message)?;
    Ok(bytes)
}
fn profile_file(path: &str) -> Result<Profile> {
    let raw = read_bounded(fs::File::open(path)?, 8192, "profile exceeds 8 KiB")?;
    let profile: Profile = serde_json::from_slice(&raw)?;
    profile.check()?;
    Ok(profile)
}
#[test]
fn profile_read_is_bounded() {
    let input = [42u8; 8193];
    assert!(read_bounded(&input[..], 8192, "profile").is_err());
    assert_eq!(
        read_bounded(&input[..8192], 8192, "profile").unwrap().len(),
        8192
    );
}
fn root() -> Result<PathBuf> {
    for dir in [
        env::current_dir()?,
        env::current_exe()?.parent().unwrap().to_path_buf(),
    ] {
        for p in dir.ancestors() {
            if p.join("timing/capture.py").is_file() {
                return Ok(p.to_path_buf());
            }
        }
    }
    Err("capture requires the source workspace".into())
}
fn run() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("help");
    let python = if cfg!(windows) { "python" } else { "python3" };
    if cmd == "capture" || (cmd == "validate" && args.len() == 1) {
        let file = if cmd == "capture" {
            "timing/capture.py"
        } else {
            "timing/tests/verify.py"
        };
        ensure(
            Command::new(python)
                .arg("-B")
                .arg(root()?.join(file))
                .args(&args[1..])
                .status()?
                .success(),
            "producer or validation failed",
        )?;
        return Ok(());
    }
    if !matches!(
        cmd,
        "report" | "analyze" | "inspect" | "compare" | "sensitivity" | "optimize" | "validate"
    ) {
        println!("SeedTiming {} | capture ELF -o FILE | analyze FILE [--model count|documented|pipeline|memory] [--profile JSON] [--elf ELF] [--callback INDEX] [--json] | inspect FILE | report FILE --html OUTPUT | compare FILE [FILE] [--alternative JSON] | validate [FILE] | optimize FILE | sensitivity FILE | --csv | --progress", env!("CARGO_PKG_VERSION"));
        return ensure(matches!(cmd, "help" | "--help" | "-h"), "unknown command");
    }
    let path = Path::new(args.get(1).ok_or("trace path required")?);
    let mut i = 2;
    let mut second = None;
    if cmd == "compare" && args.get(i).is_some_and(|s| !s.starts_with("--")) {
        second = Some(Path::new(&args[i]));
        i += 1
    }
    let mut profile = Profile::default();
    let mut alt = None;
    let mut level = 3;
    let mut focus = None;
    let mut elf = None;
    let mut json_out = cmd == "inspect";
    let mut csv = false;
    let mut progress = false;
    let mut html = None;
    while i < args.len() {
        let flag = &args[i];
        i += 1;
        if flag == "--csv" {
            csv = true;
            continue;
        }
        if flag == "--progress" {
            progress = true;
            continue;
        }
        if flag == "--json" {
            json_out = true;
            continue;
        }
        let val = args.get(i).ok_or("option value required")?;
        i += 1;
        match flag.as_str() {
            "--profile" => profile = profile_file(val)?,
            "--alternative" => alt = Some(profile_file(val)?),
            "--elf" => elf = Some(Path::new(val)),
            "--callback" => {
                ensure(
                    matches!(cmd, "analyze" | "inspect"),
                    "callback focus requires analyze or inspect",
                )?;
                focus = Some(val.parse::<usize>()?)
            }
            "--model" => {
                level = match val.as_str() {
                    "count" => 0,
                    "documented" => 1,
                    "pipeline" => 2,
                    "memory" => 3,
                    _ => return Err("unsupported timing model".into()),
                }
            }
            "--html" => html = Some(val),
            _ => {
                return Err(format!(
                "unsupported option {flag}. Changed code and block sizes require fresh captures"
            )
                .into())
            }
        }
    }
    ensure(
        cmd == "compare" || alt.is_none(),
        "--alternative requires compare",
    )?;
    ensure(
        (cmd == "report") == html.is_some(),
        "report requires --html OUTPUT",
    )?;
    if progress {
        eprintln!("phase 1/2 · validating input and replaying");
    }
    if cmd == "inspect" && path.extension().is_some_and(|x| x == "elf") {
        use sha2::{Digest, Sha256};
        ensure(
            fs::metadata(path)?.len() <= 128 * 1024 * 1024,
            "ELF too large",
        )?;
        let b = read_bounded(fs::File::open(path)?, 128 * 1024 * 1024, "ELF too large")?;
        ensure(
            b.len() >= 52 && b.starts_with(b"\x7fELF\x01\x01") && b[18..20] == [40, 0],
            "expected ELF32 LE Arm",
        )?;
        let word = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        let off = word(28) as usize;
        let n = u16::from_le_bytes([b[44], b[45]]) as usize;
        ensure(
            n > 0 && b[42..44] == [32, 0] && off + n * 32 <= b.len(),
            "invalid program table",
        )?;
        let mut segments = vec![];
        for i in 0..n {
            let k = off + i * 32;
            if word(k) == 1 {
                ensure(
                    word(k + 4) as usize + word(k + 16) as usize <= b.len()
                        && word(k + 16) <= word(k + 20),
                    "invalid ELF range",
                )?;
                segments.push(json!({"vma":word(k+8),"load":word(k+12),"bytes":word(k+20),"region":seed_timing::memory::region(word(k+8))}));
            }
        }
        ensure(!segments.is_empty(), "no load segments")?;
        println!(
            "{}",
            json!({"schema":2,"sha256":format!("{:x}",Sha256::digest(&b)),"entry":word(24),"segments":segments})
        );
        return Ok(());
    }
    let r = seed_timing::analyze_focus(path, elf, &profile, level, focus)?;
    if progress {
        eprintln!("phase 2/2 · preparing output");
    }
    if cmd == "sensitivity" {
        let s = seed_timing::sensitivity::run(path, &r, &profile, level)?;
        if csv {
            println!("scenario,window,delta,peak,peak_delta,experimental_evidence,unpriced_events,hardware_headroom");
            for row in s["scenarios"].as_array().unwrap() {
                println!(
                    "{},{},{},{},{},{},{},unavailable",
                    row["name"],
                    row["window"],
                    row["delta"],
                    row["peak"],
                    row["peak_delta"],
                    row["timing_evidence"]["state"],
                    row["timing_evidence"]["unpriced_device_events"]
                );
            }
        } else {
            println!("{}", s)
        }
        return Ok(());
    }
    if cmd == "validate" {
        println!(
            "{}",
            json!({"schema":2,"valid_stream":true,"timing_evidence":r["timing_evidence"],"eligibility":r["eligibility"],"device_service":r["device_service"],"coverage":r["coverage"],"limitations":r["limitations"]})
        );
        return Ok(());
    }
    if cmd == "optimize" {
        println!(
            "{}",
            json!({"schema":2,"firmware":r["firmware"],"timing_evidence":r["timing_evidence"],"eligibility":r["eligibility"],"device_service":r["device_service"],"candidates":r["recommendations"],"limitations":r["limitations"]})
        );
        return Ok(());
    }
    if csv {
        ensure(
            cmd == "analyze" || cmd == "inspect",
            "unsupported CSV request",
        )?;
        println!("start_slot,end_slot,slots,modeled,conditional_utilization,experimental_evidence,unpriced_events,hardware_headroom");
        for x in r["callback"]["samples"].as_array().unwrap() {
            println!(
                "{},{},{},{},{},{},{},unavailable",
                x["start_slot"],
                x["end_slot"],
                x["slots"],
                x["modeled"],
                x["conditional_utilization"],
                r["timing_evidence"]["state"],
                r["timing_evidence"]["unpriced_device_events"]
            );
        }
        return Ok(());
    }
    if cmd == "compare" {
        ensure(
            second.is_some() || alt.is_some(),
            "provide a rebuilt trace or --alternative profile",
        )?;
        ensure(!(second.is_some() && alt.is_some()), "change only one axis")?;
        let q = alt.as_ref().unwrap_or(&profile);
        let s = analyze(second.unwrap_or(path), None, q, level)?;
        let cohort = ["board"].iter().all(|k| r[*k] == s[*k])
            && ["stimulus_sha256", "limits", "mode"]
                .iter()
                .all(|k| r["trace"][*k] == s["trace"][*k])
            && ["frames", "core_hz", "sample_hz"]
                .iter()
                .all(|k| r["configuration"][*k] == s["configuration"][*k]);
        let same = r["trace"]["pcm_sha256"] == s["trace"]["pcm_sha256"];
        let delta = |k: &str| {
            r[k]["cycles"]
                .as_i64()
                .zip(s[k]["cycles"].as_i64())
                .map(|(x, y)| x - y)
        };
        println!(
            "{}",
            json!({"kind":if second.is_some(){"C: separate executions"}else if q.relocate.is_some(){"B: address reclassification"}else{"A: fixed-path assumptions"},
 "base_timing_evidence":r["timing_evidence"],"alternative_timing_evidence":s["timing_evidence"],"base_eligibility":r["eligibility"],"alternative_eligibility":s["eligibility"],"base_device_service":r["device_service"],"alternative_device_service":s["device_service"],"matched_window":cohort,"pcm_equal":same,"base":r["firmware"],"alternative":s["firmware"],"slot_counts":[r["coverage"]["slots"].clone(),s["coverage"]["slots"].clone()],
 "conditional_cycle_difference":if cohort && same{json!({"pipeline":delta("pipeline"),"memory":delta("with_memory")})}else{Value::Null},
 "warning":"Scenario only. Polling, changed order or output invalidates a performance prediction."})
        );
    } else if let Some(target) = html {
        let mut reports = vec![];
        for opt in ["base", "llvm", "off", "fifo", "dma-first", "device"] {
            let mut q = profile.clone();
            match opt {
                "llvm" => q.prior = "llvm".into(),
                "off" => q.cache = "off".into(),
                "fifo" => q.replacement = "fifo".into(),
                "dma-first" => q.bus = "dma-first".into(),
                "device" => q.refresh = "device".into(),
                _ => (),
            }
            let mut report = analyze(path, None, &q, level)?;
            report["name"] = json!(path.file_stem().unwrap().to_string_lossy());
            report["variant"] = json!(opt);
            reports.push(report);
        }
        ensure(!Path::new(target).exists(), "output exists")?;
        fs::write(
            target,
            include_str!("../review.html").replace(
                "@@DATA@@",
                &serde_json::to_string(&reports)?.replace('<', "\\u003c"),
            ),
        )?;
    } else if json_out {
        println!("{}", r)
    } else {
        println!("{} · level {} · uncalibrated fixed path\n{} · {} unpriced events · hardware headroom unavailable\n{} counted slots · {} completed callbacks\nPipeline {} · memory scenario {} · budget {}\n{}\n{}",
 r["board"],r["level"],r["timing_evidence"]["title"],r["timing_evidence"]["unpriced_device_events"],r["coverage"]["slots"],r["callback"]["samples"].as_array().unwrap().len(),r["pipeline"]["cycles"],r["with_memory"]["cycles"],r["configuration"]["cycle_budget"],r["callback"]["classification"],r["limitations"]);
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("SeedTiming: {e}");
        std::process::exit(2)
    }
}
