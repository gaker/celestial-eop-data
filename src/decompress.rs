use std::sync::OnceLock;

use crate::EopEntry;

const MAGIC: &[u8; 4] = b"EOP1";
const FIELDS: usize = 7;

static C04: OnceLock<Vec<EopEntry>> = OnceLock::new();
static FINALS: OnceLock<Vec<EopEntry>> = OnceLock::new();

static C04_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/eop_c04.bin.zst"));
static FINALS_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/eop_finals.bin.zst"));

pub fn c04() -> &'static [EopEntry] {
    C04.get_or_init(|| decode(C04_BYTES))
}

pub fn finals() -> &'static [EopEntry] {
    FINALS.get_or_init(|| decode(FINALS_BYTES))
}

// build.rs writes both blobs at compile time, so a decode failure means the
// build itself is broken.
fn decode(compressed: &[u8]) -> Vec<EopEntry> {
    let raw = zstd::decode_all(compressed).expect("build.rs writes valid zstd data");
    let body = raw
        .strip_prefix(MAGIC)
        .expect("build.rs writes the EOP1 magic");
    let (words, partial_word) = body.as_chunks::<8>();
    let (records, partial_record) = words.as_chunks::<FIELDS>();
    assert!(
        partial_word.is_empty() && partial_record.is_empty(),
        "build.rs writes whole records"
    );
    records.iter().map(parse_record).collect()
}

fn parse_record(words: &[[u8; 8]; FIELDS]) -> EopEntry {
    let [mjd, x_p, y_p, ut1_utc, lod, dx, dy] = words.map(f64::from_le_bytes);
    EopEntry {
        mjd,
        x_p,
        y_p,
        ut1_utc,
        lod,
        dx,
        dy,
    }
}
