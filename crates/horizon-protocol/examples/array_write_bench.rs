//! Time the big-endian array writers a saved or sent chunk goes through: NBT
//! `LongArray`/`IntArray` payloads and a column's `Section::write`.
//!
//! cargo run --profile fast -p horizon-protocol --example array_write_bench -- [REPEATS]
//!
//! Prints the median and range over REPEATS (default 9) and an FNV-1a hash of
//! every output, so two builds can be compared for speed and for equal bytes.
use horizon_core::nbt::{Limits, NamedTag, Tag, write_named};
use horizon_protocol::{
    buf::Writer,
    chunk::{BIOMES, BLOCKS, ChunkData, Paletted, Section, Strategy},
};
use std::{hint::black_box, time::Instant};

/// xorshift64* with a fixed seed: the same fixtures on every run.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn measure(name: &str, repeats: usize, iterations: usize, run: impl Fn() -> Vec<u8>) {
    let expected = run();
    let mut samples: Vec<f64> = (0..repeats)
        .map(|_| {
            let start = Instant::now();
            for _ in 0..iterations {
                black_box(run());
            }
            start.elapsed().as_secs_f64() * 1e9 / iterations as f64
        })
        .collect();
    assert_eq!(run(), expected, "{name}: output changed between runs");
    samples.sort_by(f64::total_cmp);
    println!(
        "{name:<24} {:>10.0} ns/op ({:.0}..{:.0})  {:>7} bytes  fnv {:016x}",
        samples[repeats / 2],
        samples[0],
        samples[repeats - 1],
        expected.len(),
        fnv(&expected),
    );
}

fn section(rng: &mut Rng, blocks: u64) -> Section {
    let states: Vec<i32> = (0..BLOCKS).map(|_| (rng.next() % blocks) as i32).collect();
    let biomes: Vec<i32> = (0..BIOMES).map(|_| (rng.next() % 3) as i32).collect();
    Section {
        non_empty: BLOCKS as i16,
        fluids: 0,
        states: Paletted::from_values(&states, Strategy::Blocks, 16),
        biomes: Paletted::from_values(&biomes, Strategy::Biomes, 7),
    }
}

fn main() {
    let repeats = std::env::args()
        .nth(1)
        .map_or(9, |arg| arg.parse().expect("REPEATS is a number"));
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);

    let longs = NamedTag {
        name: "".into(),
        tag: Tag::LongArray((0..4096).map(|_| rng.next() as i64).collect()),
    };
    let ints = NamedTag {
        name: "".into(),
        tag: Tag::IntArray((0..4096).map(|_| rng.next() as i32).collect()),
    };
    // A UUID is a four-int array: bulk writing must not cost short arrays.
    let uuids = NamedTag {
        name: "".into(),
        tag: Tag::List(
            (0..256)
                .map(|_| Tag::IntArray((0..4).map(|_| rng.next() as i32).collect()))
                .collect(),
        ),
    };
    for (name, root) in [
        ("nbt_long_array_4096", &longs),
        ("nbt_int_array_4096", &ints),
        ("nbt_uuid_arrays_256", &uuids),
    ] {
        measure(name, repeats, 5_000, || {
            write_named(black_box(root), Limits::default()).expect("fixture fits the limits")
        });
    }

    let column: Vec<Section> = (0..24)
        .map(|i| section(&mut rng, [1, 12, 40, 200][i % 4]))
        .collect();
    measure("column_sections_24", repeats, 2_000, || {
        ChunkData::from_sections(black_box(&column))
    });
    // As `lan::chunks` sends a section: into a buffer reserved for it.
    measure("reserved_section_write", repeats, 20_000, || {
        let section = black_box(&column[3]);
        let mut w = Writer::new();
        w.data.reserve(section.wire_size());
        section.write(&mut w);
        w.data
    });
    let heightmap: Vec<i64> = (0..37).map(|_| rng.next() as i64).collect();
    measure("heightmap_long_array", repeats, 200_000, || {
        let mut w = Writer::new();
        w.long_array(black_box(&heightmap));
        w.data
    });
}
