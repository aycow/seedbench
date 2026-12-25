use crate::{ensure, Result};
use flate2::bufread::ZlibDecoder;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufRead, BufReader, Read},
    path::Path,
};

#[derive(Deserialize, Debug, Clone)]
pub struct Op {
    pub pc: u32,
    pub size: u32,
    pub code: u32,
    pub op: String,
    pub args: String,
    pub kind: String,
    pub read: Vec<String>,
    pub write: Vec<String>,
}
#[derive(Deserialize, Debug)]
pub struct Symbol {
    pub name: String,
    pub address: u32,
    pub size: u32,
    pub kind: String,
}
#[derive(Debug, Clone, Copy)]
pub struct Event(pub u32, pub u32, pub u32, pub u32, pub u64);
pub struct Trace {
    pub head: Value,
    pub ops: BTreeMap<u32, Op>,
    pub symbols: Vec<Symbol>,
    pub bytes: u64,
    pub raw: u64,
    reader: Box<dyn BufRead>,
}
fn hash(r: impl Read) -> Result<String> {
    let mut d = Sha256::new();
    let mut src = r;
    std::io::copy(&mut src, &mut d)?;
    Ok(format!("{:x}", d.finalize()))
}
pub fn num(h: &Value, k: &str) -> Result<u64> {
    h[k].as_u64()
        .ok_or_else(|| format!("missing unsigned {k}").into())
}
impl Trace {
    pub fn open(path: &Path, elf: Option<&Path>) -> Result<Self> {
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
        let mut h: Value = serde_json::from_slice(&hdr)?;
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
        let mut ops = BTreeMap::new();
        for mut v in serde_json::from_value::<Vec<Op>>(h["ops"].take())? {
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
            ensure(ops.insert(v.pc, v).is_none(), "duplicate PC")?;
        }
        let symbols = serde_json::from_value(h["symbols"].take())?;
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
            bytes,
            raw,
        })
    }
    pub fn stream(
        &mut self,
        mut visit: impl FnMut(Event, &BTreeMap<u32, Op>) -> Result<()>,
    ) -> Result<()> {
        let mut digest = Sha256::new();
        let mut bytes = [0; 24];
        for _ in 0..self.raw / 24 {
            self.reader.read_exact(&mut bytes)?;
            digest.update(bytes);
            let word = |n: usize| u32::from_le_bytes(bytes[n * 4..n * 4 + 4].try_into().unwrap());
            visit(
                Event(
                    word(0),
                    word(1),
                    word(2),
                    word(3),
                    u64::from_le_bytes(bytes[16..24].try_into()?),
                ),
                &self.ops,
            )?;
        }
        ensure(self.reader.fill_buf()?.is_empty(), "unexpected extra event")?;
        ensure(
            self.head["events_sha256"] == format!("{:x}", digest.finalize()),
            "payload digest",
        )?;
        Ok(())
    }
}
