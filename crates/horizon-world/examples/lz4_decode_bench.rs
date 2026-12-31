//! Decoding LZ4 region chunks (`region-file-compression=lz4`), headless and
//! without game data: `cargo run --profile fast -p horizon-world --example
//! lz4_decode_bench`. Prints ns per chunk and a hash of the decoded bytes,
//! which two builds must agree on.
use horizon_world::compression::Compression;
use sha2::{Digest, Sha256};
use std::{hint::black_box, time::Instant};

const CHUNKS: usize = 32;
const ROUNDS: usize = 40;
const SAMPLES: usize = 9;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// The bytes a saved chunk is made of: section palettes, packed block states
/// in runs, full and empty light, and packed heightmaps.
fn chunk(rng: &mut Rng) -> Vec<u8> {
    let mut out = Vec::new();
    for section in 0..24u8 {
        out.extend(b"\x01\x00\x01Y");
        out.push(section);
        for name in ["stone", "deepslate", "andesite", "gravel", "coal_ore"] {
            out.extend(b"\x08\x00\x04Name\x00\x13minecraft:");
            out.extend(name.as_bytes());
        }
        // Underground sections hold noise, those above it are air.
        if section < 10 {
            let mut state = 0;
            for _ in 0..256 {
                let mut long = 0u64;
                for _ in 0..16 {
                    if rng.next().is_multiple_of(12) {
                        state = rng.next() % 5;
                    }
                    long = long << 4 | state;
                }
                out.extend(long.to_be_bytes());
            }
        }
        out.extend(b"\x07\x00\x08SkyLight\x00\x00\x08\x00");
        out.extend([if section < 10 { 0 } else { 0xff }; 2048]);
        out.extend(b"\x07\x00\x0aBlockLight\x00\x00\x08\x00");
        out.extend([0; 2048]);
    }
    for _ in 0..4 {
        for _ in 0..37 {
            out.extend((0x0100_8040_2010_0804 ^ (rng.next() & 0x3)).to_be_bytes());
        }
    }
    out
}

fn main() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let chunks: Vec<_> = (0..CHUNKS).map(|_| chunk(&mut rng)).collect();
    let stored: Vec<_> = chunks
        .iter()
        .map(|c| Compression::Lz4.encode(c).unwrap())
        .collect();
    let mut out = Vec::new();
    let mut hash = Sha256::new();
    for (bytes, want) in stored.iter().zip(&chunks) {
        out.clear();
        Compression::Lz4
            .decode_into(bytes, 1 << 24, &mut out)
            .unwrap();
        assert_eq!(&out, want);
        hash.update(&out);
    }
    let mut samples: Vec<f64> = (0..SAMPLES)
        .map(|_| {
            let start = Instant::now();
            for _ in 0..ROUNDS {
                for bytes in &stored {
                    out.clear();
                    Compression::Lz4
                        .decode_into(black_box(bytes), 1 << 24, &mut out)
                        .unwrap();
                    black_box(&out);
                }
            }
            start.elapsed().as_nanos() as f64 / (ROUNDS * CHUNKS) as f64
        })
        .collect();
    samples.sort_unstable_by(f64::total_cmp);
    println!(
        "chunk bytes {} stored {}: {:.0} ns/chunk (median of {SAMPLES}), hash {:x}",
        chunks[0].len(),
        stored[0].len(),
        samples[SAMPLES / 2],
        hash.finalize()
    );
}
