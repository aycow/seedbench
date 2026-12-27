//! DTRACE1 streaming reader, adapted from timing/src/trace.rs. Keep integrity checks
//! independent of reuse. Executable images and event payloads are never memoized here.
use flate2::bufread::ZlibDecoder;
use seed_timing::{
    ensure,
    trace::num,
    trace::{Event, Op, Symbol},
    Result,
};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{cell::RefCell, sync::Arc};
use std::{
    fs::File,
    io::{BufRead, BufReader, Read},
    path::Path,
};

#[derive(Deserialize)]
struct Header<'a> {
    #[serde(borrow)]
    ops: &'a serde_json::value::RawValue,
    #[serde(borrow)]
    symbols: &'a serde_json::value::RawValue,
    #[serde(flatten)]
    head: serde_json::Map<String, Value>,
}
// A single, bounded entry. Exact serialized dictionary equality includes PC,
// instruction bytes, operand metadata and any additional producer fields.
#[derive(Default)]
struct Last<T> {
    key: String,
    text: String,
    entries: Arc<Vec<T>>,
}
fn reuse<T>(
    slot: &RefCell<Option<Last<T>>>,
    key: &str,
    text: &str,
    parse: impl FnOnce() -> Result<Vec<T>>,
) -> Result<Arc<Vec<T>>> {
    let mut cache = slot.borrow_mut();
    if let Some(last) = cache.as_ref() {
        if last.key == key && last.text == text {
            return Ok(last.entries.clone());
        }
    }
    *cache = None;
    let entries = Arc::new(parse()?);
    if text.len() <= 1024 * 1024 {
        *cache = Some(Last {
            key: key.into(),
            text: text.into(),
            entries: entries.clone(),
        });
    }
    Ok(entries)
}
thread_local! {
    static OPS:RefCell<Option<Last<Op>>>=const{RefCell::new(None)};
    static SYMBOLS:RefCell<Option<Last<Symbol>>>=const{RefCell::new(None)};
}
pub struct Trace {
    pub head: Value,
    pub ops: Arc<Vec<Op>>,
    pub symbols: Arc<Vec<Symbol>>,
    pub raw: u64,
    reader: Box<dyn BufRead>,
}
fn hash(r: impl Read) -> Result<String> {
    let mut d = Sha256::new();
    let mut src = r;
    std::io::copy(&mut src, &mut d)?;
    Ok(format!("{:x}", d.finalize()))
}
impl Trace {
    pub fn open(path: &Path, elf: Option<&Path>) -> Result<Self> {
        #[cfg(windows)]
        let mut file = {
            use std::os::windows::fs::OpenOptionsExt;
            File::options().read(true).share_mode(1).open(path)?
        };
        #[cfg(not(windows))]
        let mut file = File::open(path)?;
        let bytes = file.metadata()?.len();
        ensure((44..=128 * 1024 * 1024).contains(&bytes), "trace size")?;
        let mut prefix = [0; 12];
        file.read_exact(&mut prefix)?;
        ensure(&prefix[..8] == b"DTRACE1\n", "magic")?;
        let len = u32::from_le_bytes(prefix[8..].try_into()?) as usize;
        ensure(
            len <= 16 * 1024 * 1024 && len as u64 + 44 <= bytes,
            "header length",
        )?;
        let mut hdr = vec![0; len];
        file.read_exact(&mut hdr)?;
        let header: Header = serde_json::from_slice(&hdr)?;
        let h = Value::Object(header.head);
        let payload = bytes - len as u64 - 44;
        ensure(
            h["schema"] == 1 && num(&h, "payload_bytes")? == payload,
            "version or payload size",
        )?;
        let mut digest = Sha256::new();
        digest.update(prefix);
        digest.update(&hdr);
        std::io::copy(&mut (&mut file).take(payload), &mut digest)?;
        let mut seal = [0; 32];
        file.read_exact(&mut seal)?;
        ensure(digest.finalize()[..] == seal, "trace checksum mismatch")?;
        let raw = num(&h, "raw_bytes")?;
        ensure(
            raw <= 128 * 1024 * 1024 && raw % 24 == 0 && raw / 24 == num(&h, "records")?,
            "event count",
        )?;
        ensure(
            h["complete"] == true && h["drops"] == 0,
            "dropped events or unreconciled counter",
        )?;
        let sha = h["firmware"]["sha256"].as_str().ok_or("missing ELF ID")?;
        ensure(
            sha.len() == 64 && sha.bytes().all(|c| c.is_ascii_hexdigit()),
            "invalid ELF fingerprint",
        )?;
        if let Some(p) = elf {
            ensure(hash(File::open(p)?)? == sha, "ELF fingerprint mismatch")?
        }
        let delta = num(&h["end"], "counter")?
            .checked_sub(num(&h["start"], "counter")?)
            .ok_or("counter regression")?;
        ensure(
            delta == num(&h, "all_slots")? && num(&h, "observed_slots")? <= delta,
            "counter disagreement",
        )?;
        ensure(
            num(&h["end"], "virtual_ns")? > num(&h["start"], "virtual_ns")?,
            "invalid interval",
        )?;
        ensure(
            matches!(
                h["mode"].as_str(),
                Some("summary" | "branch" | "cache" | "memory" | "interrupt" | "full")
            ),
            "unsupported capture",
        )?;
        let key = serde_json::to_string(&(
            sha,
            &h["decoder"],
            &h["mode"],
            &h["producer"],
            &h["code_generation"],
            "Thumb",
        ))?;
        let ops = OPS.with(|slot| {
            reuse(slot, &key, header.ops.get(), || {
                let mut ops: Vec<Op> = serde_json::from_str(header.ops.get())?;
                ensure(ops.len() <= 65536, "instruction dictionary too large")?;
                for v in &mut ops {
                    ensure(
                        v.pc % 2 == 0 && v.size == if (v.code & 65535) >> 11 >= 29 { 4 } else { 2 },
                        "Thumb width",
                    )?;
                    if v.op.starts_with("ldr") && v.args.starts_with("pc,") {
                        v.kind = if v.args.contains("[sp") {
                            "return"
                        } else {
                            "branch"
                        }
                        .into();
                    }
                    if v.op.starts_with("vsel") {
                        v.kind = "selectfp".into();
                        if !v.read.iter().any(|r| r == "cpsr") {
                            v.read.push("cpsr".into())
                        }
                    }
                    if v.op.starts_with("vmaxnm") || v.op.starts_with("vminnm") {
                        v.kind = "minmaxfp".into()
                    }
                    if ["adc", "sbc", "rrx"].iter().any(|x| v.op.starts_with(x))
                        && !v.read.iter().any(|x| x == "cpsr")
                    {
                        v.read.push("cpsr".into())
                    }
                    ensure(
                        v.pc.checked_add(v.size).is_some()
                            && v.args.len() <= 512
                            && v.op.len() <= 64,
                        "invalid instruction",
                    )?;
                }
                ops.sort_unstable_by_key(|o| o.pc);
                ensure(
                    ops.windows(2).all(|pair| pair[0].pc != pair[1].pc),
                    "duplicate PC",
                )?;
                Ok(ops)
            })
        })?;
        let symbols = SYMBOLS.with(|slot| {
            reuse(slot, &key, header.symbols.get(), || {
                let mut syms: Vec<Symbol> = serde_json::from_str(header.symbols.get())?;
                ensure(
                    syms.len() <= 65536 && syms.iter().all(|s| s.name.len() <= 8192),
                    "symbol limits",
                )?;
                syms.retain(|s| s.kind == "function" && s.size > 0);
                syms.sort_unstable_by_key(|s| (s.address, s.size));
                Ok(syms)
            })
        })?;
        use std::io::{Seek, SeekFrom};
        file.seek(SeekFrom::Start(12 + len as u64))?;
        let src = BufReader::new(file.take(payload));
        let reader: Box<dyn BufRead> = match h["encoding"].as_str() {
            Some("deflate") => Box::new(BufReader::new(ZlibDecoder::new(src))),
            Some("raw") => Box::new(src),
            _ => return Err("unknown encoding".into()),
        };
        Ok(Self {
            head: h,
            ops,
            symbols,
            reader,
            raw,
        })
    }
    pub fn stream(&mut self, mut visit: impl FnMut(Event) -> Result<()>) -> Result<()> {
        let mut digest = Sha256::new();
        let mut buf = [0; 24 * 1024];
        let mut left = self.raw as usize;
        while left != 0 {
            let count = left.min(buf.len());
            let chunk = &mut buf[..count];
            self.reader.read_exact(chunk)?;
            digest.update(&*chunk);
            left -= count;
            for bytes in chunk.chunks_exact(24) {
                let word =
                    |n: usize| u32::from_le_bytes(bytes[n * 4..n * 4 + 4].try_into().unwrap());
                visit(Event(
                    word(0),
                    word(1),
                    word(2),
                    word(3),
                    u64::from_le_bytes(bytes[16..24].try_into()?),
                ))?;
            }
        }
        ensure(self.reader.fill_buf()?.is_empty(), "unexpected extra event")?;
        ensure(
            self.head["events_sha256"] == format!("{:x}", digest.finalize()),
            "payload digest",
        )?;
        Ok(())
    }
}
