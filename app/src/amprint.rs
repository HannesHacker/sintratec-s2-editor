//! The .amprint print-job file (checked against Lampe.amprint / printJob.amprint written by Central 2):
//! a ZIP with `smdpIndex` (JSON), `s2pex/` (directory) and `s2pex/payload` (binary, little-endian).

use std::io::{Read, Write};
use std::path::Path;

pub const MAGIC: [u8; 4] = [0x5B, 0x2C, 0x39, 0x31];
pub const TYPE_HATCH: i32 = 200;
pub const TYPE_CONTOUR: i32 = 300;
#[allow(dead_code)]
pub const POWER_ON: i32 = 100;
pub const POWER_OFF: i32 = 0;
pub const SPEED_NORMAL: i32 = 3_000_000;
pub const SPEED_FAST: i32 = 30_000_000;

/// One point of a laser path: x/y in file units (µm at scale 1, 0/0 = bed centre).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rec {
    pub x: i32,
    pub y: i32,
    pub power: i32,
    pub speed: i32,
    pub typ: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Job {
    pub name: String,
    pub material_id: u32,
    pub layers: Vec<Vec<Rec>>,
}

/// Payload bytes: magic, layer count, material id, then per layer a point count and 20-byte records.
pub fn encode_payload(job: &Job) -> Vec<u8> {
    let total: usize = job.layers.iter().map(|l| 4 + l.len() * 20).sum();
    let mut b = Vec::with_capacity(12 + total);
    b.extend_from_slice(&MAGIC);
    b.extend_from_slice(&(job.layers.len() as u32).to_le_bytes());
    b.extend_from_slice(&job.material_id.to_le_bytes());
    for layer in &job.layers {
        b.extend_from_slice(&(layer.len() as u32).to_le_bytes());
        for r in layer {
            for v in [r.x, r.y, r.power, r.speed, r.typ] {
                b.extend_from_slice(&v.to_le_bytes());
            }
        }
    }
    b
}

pub fn decode_payload(b: &[u8], name: &str) -> Result<Job, String> {
    if b.len() < 12 || b[0..4] != MAGIC {
        return Err("Kein s2pex-Payload (Kennung 5B 2C 39 31 fehlt)".into());
    }
    let u = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let n_layers = u(4) as usize;
    let material_id = u(8);
    let mut off = 12;
    let mut layers = Vec::with_capacity(n_layers);
    for l in 0..n_layers {
        if off + 4 > b.len() {
            return Err(format!("Payload endet in Schicht {l}"));
        }
        let n = u(off) as usize;
        off += 4;
        if off + n * 20 > b.len() {
            return Err(format!("Payload endet in Schicht {l}"));
        }
        let mut layer = Vec::with_capacity(n);
        for k in 0..n {
            let o = off + k * 20;
            let s = |j: usize| u(o + j * 4) as i32;
            layer.push(Rec { x: s(0), y: s(1), power: s(2), speed: s(3), typ: s(4) });
        }
        off += n * 20;
        layers.push(layer);
    }
    if off != b.len() {
        return Err(format!("{} Byte nach der letzten Schicht", b.len() - off));
    }
    Ok(Job { name: name.to_string(), material_id, layers })
}

/// CRC32 of the payload, its 4 bytes little-endian as lowercase hex (0xCA52217E → "7e2152ca").
pub fn checksum(payload: &[u8]) -> String {
    crc32fast::hash(payload).to_le_bytes().iter().map(|b| format!("{b:02x}")).collect()
}

fn json_escape(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

/// smdpIndex exactly as Central 2 writes it (2-space indent, string values, no trailing newline).
pub fn index_json(name: &str, checksum: &str, layers: usize, material_id: u32) -> String {
    format!(
        "{{\n  \"format\": \"smdp\",\n  \"version\": \"1\",\n  \"modules\": [\n    {{\n      \"id\": \"s2pex\",\n      \"version\": \"2\",\n      \"configuration\": {{\n        \"name\": \"{}\",\n        \"checksum\": \"{}\",\n        \"numberOfLayers\": \"{}\",\n        \"materialID\": \"{}\",\n        \"targetLaserCalibrationVersion\": \"1\"\n      }}\n    }}\n  ]\n}}",
        json_escape(name),
        checksum,
        layers,
        material_id
    )
}

/// A loaded file: the decoded job plus what it really contained, for the self-test.
pub struct Loaded {
    pub job: Job,
    pub payload: Vec<u8>,
    pub index_checksum: String,
    pub index_layers: usize,
}

pub fn read_file(path: &Path) -> Result<Loaded, String> {
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    let mut index = String::new();
    zip.by_name("smdpIndex").map_err(|e| format!("smdpIndex: {e}"))?.read_to_string(&mut index).map_err(|e| e.to_string())?;
    let mut payload = Vec::new();
    zip.by_name("s2pex/payload").map_err(|e| format!("s2pex/payload: {e}"))?.read_to_end(&mut payload).map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_str(&index).map_err(|e| format!("smdpIndex: {e}"))?;
    let cfg = &v["modules"][0]["configuration"];
    let s = |k: &str| cfg[k].as_str().unwrap_or_default().to_string();
    let name = s("name");
    let job = decode_payload(&payload, &name)?;
    Ok(Loaded { job, payload, index_checksum: s("checksum"), index_layers: s("numberOfLayers").parse().unwrap_or(0) })
}

/// Everything that must hold before a file is written; returns the payload when it does.
pub fn validate(job: &Job, bed_radius_units: f64) -> Result<Vec<u8>, String> {
    if job.layers.is_empty() {
        return Err("Keine Schichten zum Exportieren".into());
    }
    let r2 = bed_radius_units * bed_radius_units;
    for (l, layer) in job.layers.iter().enumerate() {
        if let Some(p) = layer.iter().find(|p| (p.x as f64).powi(2) + (p.y as f64).powi(2) > r2) {
            return Err(format!("Schicht {l}: Punkt ({}, {}) liegt außerhalb des Bettkreises", p.x, p.y));
        }
    }
    let payload = encode_payload(job);
    let n = u32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]) as usize;
    if n != job.layers.len() {
        return Err("Schichtanzahl im Kopf stimmt nicht".into());
    }
    Ok(payload)
}

pub fn write_file(path: &Path, job: &Job, payload: &[u8]) -> Result<String, String> {
    let f = std::fs::File::create(path).map_err(|e| e.to_string())?;
    write_to(f, job, payload)
}

/// The whole .amprint file in memory (for uploading without saving); returns bytes and checksum.
pub fn to_bytes(job: &Job, payload: &[u8]) -> Result<(Vec<u8>, String), String> {
    let mut c = std::io::Cursor::new(Vec::new());
    let crc = write_to(&mut c, job, payload)?;
    Ok((c.into_inner(), crc))
}

fn write_to<W: std::io::Write + std::io::Seek>(f: W, job: &Job, payload: &[u8]) -> Result<String, String> {
    use zip::write::SimpleFileOptions;
    let crc = checksum(payload);
    let index = index_json(&job.name, &crc, job.layers.len(), job.material_id);
    let mut z = zip::ZipWriter::new(f);
    let deflate = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let e = |e: zip::result::ZipError| e.to_string();
    z.start_file("smdpIndex", deflate).map_err(e)?;
    z.write_all(index.as_bytes()).map_err(|e| e.to_string())?;
    z.add_directory("s2pex/", stored).map_err(e)?;
    z.start_file("s2pex/payload", deflate).map_err(e)?;
    z.write_all(payload).map_err(|e| e.to_string())?;
    z.finish().map_err(e)?;
    Ok(crc)
}

/// Self-test: decode and re-encode a loaded file; payload and checksum must be bit-identical.
pub fn roundtrip_report(l: &Loaded) -> String {
    let again = encode_payload(&l.job);
    let crc_orig = checksum(&l.payload);
    let crc_new = checksum(&again);
    let same = again == l.payload;
    format!(
        "Payload {} ({} Byte), Prüfsumme neu {} / Original-Index {} / Original-Payload {}, Schichten {} (Index {}) → {}",
        if same { "bitgleich" } else { "VERSCHIEDEN" },
        l.payload.len(),
        crc_new,
        l.index_checksum,
        crc_orig,
        l.job.layers.len(),
        l.index_layers,
        if same && crc_new == l.index_checksum && l.index_layers == l.job.layers.len() { "BESTANDEN" } else { "NICHT bestanden" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_memory_file_matches_payload() {
        let job = Job { name: "Mem".into(), material_id: 190101, layers: vec![vec![Rec { x: 1, y: 2, power: 0, speed: SPEED_FAST, typ: TYPE_HATCH }, Rec { x: 3, y: 4, power: 100, speed: SPEED_NORMAL, typ: TYPE_HATCH }]] };
        let payload = validate(&job, 1.0e6).unwrap();
        let (bytes, crc) = to_bytes(&job, &payload).unwrap();
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut back = Vec::new();
        z.by_name("s2pex/payload").unwrap().read_to_end(&mut back).unwrap();
        assert_eq!(back, payload);
        let mut idx = String::new();
        z.by_name("smdpIndex").unwrap().read_to_string(&mut idx).unwrap();
        assert!(idx.contains(&crc));
    }

    #[test]
    fn checksum_byte_order_and_roundtrip() {
        // Spec example: CRC32 0xCA52217E is written as "7e2152ca".
        assert_eq!(0xCA52217Eu32.to_le_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>(), "7e2152ca");
        let job = Job {
            name: "T".into(),
            material_id: 190101,
            layers: vec![vec![
                Rec { x: -5, y: 7, power: 0, speed: SPEED_FAST, typ: TYPE_HATCH },
                Rec { x: 5, y: 7, power: 100, speed: SPEED_NORMAL, typ: TYPE_HATCH },
            ]],
        };
        let p = encode_payload(&job);
        assert_eq!(&p[0..4], &MAGIC);
        assert_eq!(p.len(), 12 + 4 + 40);
        assert_eq!(decode_payload(&p, "T").unwrap(), job);
        assert!(index_json("Lampe", "7e2152ca", 327, 190101).contains("\"numberOfLayers\": \"327\""));
        assert!(validate(&job, 3.0).is_err());
        assert!(validate(&job, 100.0).is_ok());
    }

    /// Runs against a real Central 2 file when AMPRINT_SAMPLE points to one.
    #[test]
    fn real_file_roundtrip() {
        let Ok(p) = std::env::var("AMPRINT_SAMPLE") else { return };
        let l = read_file(Path::new(&p)).unwrap();
        assert_eq!(encode_payload(&l.job), l.payload);
        assert_eq!(checksum(&l.payload), l.index_checksum);
        let dir = std::env::temp_dir().join("amprint-roundtrip.amprint");
        write_file(&dir, &l.job, &l.payload).unwrap();
        let back = read_file(&dir).unwrap();
        assert_eq!(back.payload, l.payload);
        assert_eq!(back.index_checksum, l.index_checksum);
    }
}
