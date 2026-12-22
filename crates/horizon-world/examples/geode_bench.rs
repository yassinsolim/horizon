//! Microbenchmark for the per-block sums of `GeodeFeature::place`: a default geode's 33³ blocks
//! through `geode_shells`, against asking the noise for one block at a time. Needs no game data.
//! Set `HORIZON_SIMD=scalar|sse2|sse41|avx2|avx512|auto` to compare specific ISAs.
use horizon_core::{
    noise::{Noise, NormalNoise},
    random::LegacyRandom,
};
use horizon_world::worldgen::cave::geode_shells;
use std::{hint::black_box, time::Instant};

const MULTIPLIER: f64 = 0.05;
type Points = [([i32; 3], i32); 4];

fn by_block(noise: &impl Noise, points: &Points, origin: [i32; 3], out: &mut Vec<f64>) {
    for dz in -16..=16 {
        for dy in -16..=16 {
            for dx in -16..=16 {
                let p = [origin[0] + dx, origin[1] + dy, origin[2] + dz];
                let offset =
                    f64::from(noise.get3(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])))
                        * MULTIPLIER;
                let mut shell = 0.0;
                for (point, add) in points {
                    let square: f64 = (0..3)
                        .map(|i| {
                            let d = f64::from(p[i]) - f64::from(point[i]);
                            d * d
                        })
                        .sum();
                    shell += 1.0 / (square + f64::from(*add)).sqrt() + offset;
                }
                out.push(shell);
            }
        }
    }
}

fn by_row(noise: &impl Noise, points: &Points, origin: [i32; 3], out: &mut Vec<f64>) {
    let (mut offsets, mut shells) = ([0.0; 33], [0.0; 33]);
    for dz in -16..=16 {
        for dy in -16..=16 {
            let first = [origin[0] - 16, origin[1] + dy, origin[2] + dz];
            geode_shells(noise, MULTIPLIER, points, first, &mut offsets, &mut shells);
            out.extend_from_slice(&shells);
        }
    }
}

fn main() {
    let noise = NormalNoise::create_parity(-4, &[1.0])
        .expect("noise")
        .create(&mut LegacyRandom::new(42))
        .expect("noise");
    let geodes: Vec<([i32; 3], Points)> = (0..32)
        .map(|i| {
            let o = [i * 977 - 15_000, i * 3 - 58, 9_000 - i * 613];
            let at = |x, y, z| [o[0] + x, o[1] + y, o[2] + z];
            let points = [
                (at(4, 5, 6), 1),
                (at(6, 4, 4), 2),
                (at(5, 6, 5), 1),
                (at(4, 4, 6), 2),
            ];
            (o, points)
        })
        .collect();
    let mut single = Vec::with_capacity(33 * 33 * 33);
    let mut rows = Vec::with_capacity(33 * 33 * 33);
    for (origin, points) in &geodes {
        single.clear();
        rows.clear();
        by_block(&noise, points, *origin, &mut single);
        by_row(&noise, points, *origin, &mut rows);
        assert!(
            single
                .iter()
                .map(|v| v.to_bits())
                .eq(rows.iter().map(|v| v.to_bits())),
            "the sums differ at {origin:?}"
        );
    }
    println!("{} geodes, all sums bit-identical", geodes.len());
    for round in 1..=7 {
        let mut time = |run: &dyn Fn(&Points, [i32; 3], &mut Vec<f64>)| {
            let start = Instant::now();
            for (origin, points) in &geodes {
                rows.clear();
                run(black_box(points), *origin, &mut rows);
                black_box(&rows);
            }
            start.elapsed().as_secs_f64() * 1e6 / geodes.len() as f64
        };
        let old = time(&|points, origin, out| by_block(&noise, points, origin, out));
        let new = time(&|points, origin, out| by_row(&noise, points, origin, out));
        println!(
            "round {round}: by block {old:8.1} us/geode, by row {new:8.1} us/geode, {:.2}x",
            old / new
        );
    }
}
