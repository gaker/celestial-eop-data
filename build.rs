use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 4] = b"EOP1";
const RECORD_SIZE: usize = 7 * 8; // 7 x f64

type BuildResult<T> = Result<T, Box<dyn Error>>;

fn main() -> BuildResult<()> {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let out_dir = PathBuf::from(env::var("OUT_DIR")?);

    println!("cargo:rerun-if-changed=data/eopc04.1962-now");
    println!("cargo:rerun-if-changed=data/finals2000A.all");
    println!("cargo:rerun-if-changed=data/timestamp.txt");

    let c04_records = parse_c04(&manifest.join("data/eopc04.1962-now"))?;
    let finals_records = parse_finals(&manifest.join("data/finals2000A.all"))?;
    let timestamp = read_timestamp(&manifest.join("data/timestamp.txt"))?;

    compress_and_write(&c04_records, &out_dir.join("eop_c04.bin.zst"))?;
    compress_and_write(&finals_records, &out_dir.join("eop_finals.bin.zst"))?;
    write_file(&out_dir.join("eop_timestamp.txt"), timestamp.as_bytes())?;

    eprintln!(
        "eop-data: {} C04 records, {} finals records, timestamp={}",
        c04_records.len(),
        finals_records.len(),
        timestamp,
    );
    Ok(())
}

fn read_file(path: &Path) -> BuildResult<String> {
    fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()).into())
}

fn write_file(path: &Path, contents: &[u8]) -> BuildResult<()> {
    fs::write(path, contents).map_err(|e| format!("cannot write {}: {e}", path.display()).into())
}

fn non_empty(records: Vec<[f64; 7]>, path: &Path) -> BuildResult<Vec<[f64; 7]>> {
    if records.is_empty() {
        return Err(format!("no EOP records parsed from {}", path.display()).into());
    }
    Ok(records)
}

/// The update workflow writes the UTC date it downloaded the data files as YYYY-MM-DD.
fn read_timestamp(path: &Path) -> BuildResult<String> {
    let content = read_file(path)?;
    let date = content.trim();
    let is_iso_date = date.len() == 10
        && date.char_indices().all(|(i, c)| match i {
            4 | 7 => c == '-',
            _ => c.is_ascii_digit(),
        });
    if !is_iso_date {
        return Err(format!("{} holds '{date}', expected YYYY-MM-DD", path.display()).into());
    }
    Ok(date.to_string())
}

/// C04 format: fixed-width, `#` header lines, then data.
/// Cols (0-indexed): MJD=16..26, xp=26..38, yp=38..50, UT1-UTC=50..62, dX=62..74, dY=74..86
/// LOD=110..122
fn parse_c04(path: &Path) -> BuildResult<Vec<[f64; 7]>> {
    let records = read_file(path)?
        .lines()
        .filter(|line| !line.starts_with('#') && line.len() >= 120)
        .filter_map(parse_c04_line)
        .collect();
    non_empty(records, path)
}

fn parse_c04_line(line: &str) -> Option<[f64; 7]> {
    let f = |start: usize, end: usize| -> Option<f64> {
        line.get(start..end)?.trim().parse::<f64>().ok()
    };
    let mjd = f(16, 26)?;
    let xp = f(26, 38)?;
    let yp = f(38, 50)?;
    let ut1_utc = f(50, 62)?;
    // C04 dX/dY are in arcseconds; convert to milliarcseconds
    let dx = f(62, 74)? * 1000.0;
    let dy = f(74, 86)? * 1000.0;
    // C04 LOD is in seconds
    let lod = f(110, 122)?;
    Some([mjd, xp, yp, ut1_utc, lod, dx, dy])
}

/// finals2000A format: fixed-width, 188 chars per line.
/// Column positions (0-indexed):
///   MJD: 7..15, xp: 18..27, yp: 37..46, UT1-UTC: 58..68, LOD: 79..86
///   dX: 97..106, dY: 116..125
fn parse_finals(path: &Path) -> BuildResult<Vec<[f64; 7]>> {
    let records = read_file(path)?
        .lines()
        .filter(|line| line.len() >= 79)
        .filter_map(parse_finals_line)
        .collect();
    non_empty(records, path)
}

fn parse_finals_line(line: &str) -> Option<[f64; 7]> {
    let f = |start: usize, end: usize| -> Option<f64> {
        let s = line.get(start..end)?.trim();
        if s.is_empty() {
            return None;
        }
        s.parse::<f64>().ok()
    };
    let mjd = f(7, 15)?;
    let xp = f(18, 27)?;
    let yp = f(37, 46)?;
    let ut1_utc = f(58, 68)?;
    // Finals LOD is in milliseconds; convert to seconds
    let lod = f(79, 86).unwrap_or(0.0) * 0.001;
    // Finals dX/dY are already in milliarcseconds
    let dx = f(97, 106).unwrap_or(0.0);
    let dy = f(116, 125).unwrap_or(0.0);
    Some([mjd, xp, yp, ut1_utc, lod, dx, dy])
}

fn compress_and_write(records: &[[f64; 7]], out_path: &Path) -> BuildResult<()> {
    let mut raw = Vec::with_capacity(MAGIC.len() + records.len() * RECORD_SIZE);
    raw.extend_from_slice(MAGIC);
    for rec in records {
        for val in rec {
            raw.extend_from_slice(&val.to_le_bytes());
        }
    }
    let compressed = zstd::encode_all(&raw[..], 19)?;
    write_file(out_path, &compressed)
}
