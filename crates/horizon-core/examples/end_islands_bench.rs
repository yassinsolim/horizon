//! Microbenchmark for `EndIslandSampler`: terrain volumes and biome lookups over neighbouring
//! chunks, and isolated lookups far apart. Prints nanoseconds and a hash of every value.
//!
//! `cargo run --profile fast -p horizon-core --example end_islands_bench`
use horizon_core::{
    density::{DensitySampler, EndIslandSampler, SamplerContext},
    noise::DensityVolume,
};
use std::{hint::black_box, time::Instant};

const CHUNKS: i32 = 24;

fn mix(hash: u64, value: f32) -> u64 {
    (hash ^ u64::from(value.to_bits())).wrapping_mul(0x0100_0000_01B3)
}

/// The best time of `rounds` runs, each with a fresh sampler, per `items`.
fn measure(name: &str, rounds: u32, items: i32, mut run: impl FnMut(&EndIslandSampler) -> u64) {
    let mut best = f64::MAX;
    let mut hash = 0;
    for _ in 0..rounds {
        let sampler = EndIslandSampler::new(12345);
        let start = Instant::now();
        hash = black_box(run(black_box(&sampler)));
        best = best.min(start.elapsed().as_nanos() as f64);
    }
    println!("{name} {:.1} ns {hash:016x}", best / f64::from(items));
}

fn main() {
    let mut context = SamplerContext::default();
    // A chunk's columns at the End's 8-block cells, over a square of new chunks.
    for (name, step, size) in [("volume_8", 8, 3_i32), ("volume_4", 4, 5)] {
        let mut buffer = vec![0.0; (size * size) as usize];
        measure(name, 15, CHUNKS * CHUNKS, |sampler| {
            let mut hash = 0;
            for x in 0..CHUNKS {
                for z in 0..CHUNKS {
                    let minimum = [2000 + x * 16, 0, -1500 + z * 16];
                    let volume =
                        DensityVolume::new([size, 1, size], minimum, [step, 1, step]).unwrap();
                    sampler
                        .sample_volume(&mut context, &mut buffer, volume)
                        .unwrap();
                    hash = buffer.iter().fold(hash, |hash, &value| mix(hash, value));
                }
            }
            hash
        });
    }
    // `TheEndBiomeSource` asks for the middle of the chunk.
    measure("biome_near", 15, CHUNKS * CHUNKS, |sampler| {
        let mut hash = 0;
        for x in 0..CHUNKS {
            for z in 0..CHUNKS {
                let at = [2008 + x * 16, 64, -1492 + z * 16];
                hash = mix(hash, sampler.sample_value(&mut context, at).unwrap());
            }
        }
        hash
    });
    // Every lookup lands on cells no earlier one touched: the cost of a miss.
    measure("isolated", 15, CHUNKS * CHUNKS, |sampler| {
        let mut hash = 0;
        for x in 0..CHUNKS {
            for z in 0..CHUNKS {
                let at = [100_000 + x * 5008, 64, -90_000 + z * 7024];
                hash = mix(hash, sampler.sample_value(&mut context, at).unwrap());
            }
        }
        hash
    });
}
