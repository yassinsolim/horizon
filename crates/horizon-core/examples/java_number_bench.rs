//! Times `Double.toString`/`Float.toString` text (`java_number`) over the numbers commands, SNBT and JSON
//! write, and hashes the text so two builds can be compared. `--check` hashes every float and many doubles.
use horizon_core::{
    java_number::{double_to_string, float_to_string, format_fixed},
    random::{LegacyRandom, RandomSource},
};
use std::{hint::black_box, time::Instant};

fn fnv(mut hash: u64, text: &str) -> u64 {
    for byte in text.bytes().chain(*b"\n") {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}
const SEED: u64 = 0xcbf2_9ce4_8422_2325;

/// Every float, then doubles of random bits, short decimals, powers of two and halves.
fn check() {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(12)) as u32;
    let part = u32::MAX / threads;
    let hash = std::thread::scope(|scope| {
        let parts: Vec<_> = (0..threads)
            .map(|t| {
                scope.spawn(move || {
                    let end = if t + 1 == threads {
                        u32::MAX
                    } else {
                        (t + 1) * part - 1
                    };
                    let mut hash = (t * part..=end).fold(SEED, |hash, bits| {
                        fnv(hash, &float_to_string(f32::from_bits(bits)))
                    });
                    let mut random = LegacyRandom::new(i64::from(t));
                    for i in 0..20_000_000_u64 {
                        let bits = random.next_long() as u64;
                        let value = match i % 5 {
                            0 => f64::from_bits(bits),
                            1 => (bits % 1_000_000_000) as f64 / 10_f64.powi((bits >> 60) as i32),
                            2 => f64::from_bits(bits & 0xfff0_0000_0000_0000),
                            3 => (bits >> 11) as f64 * 2_f64.powi(-((bits & 63) as i32)),
                            _ => (bits >> 32) as f64 * 2_f64.powi(-((bits & 31) as i32)),
                        };
                        hash = fnv(hash, &double_to_string(value));
                    }
                    hash
                })
            })
            .collect();
        parts.into_iter().fold(SEED, |hash, part| {
            hash.rotate_left(7) ^ part.join().unwrap()
        })
    });
    println!("check threads={threads} hash={hash:016x}");
}

fn main() {
    if std::env::args().any(|arg| arg == "--check") {
        return check();
    }
    let mut random = LegacyRandom::new(42);
    let mut set = |f: &mut dyn FnMut(&mut LegacyRandom) -> f64| -> Vec<f64> {
        (0..4096).map(|_| f(&mut random)).collect()
    };
    let cases: [(&str, Vec<f64>); 5] = [
        (
            "whole",
            set(&mut |r| f64::from(r.next_int_bound(30_000).unwrap() - 15_000)),
        ),
        (
            "block_centre",
            set(&mut |r| f64::from(r.next_int_bound(30_000).unwrap()) - 14_999.5),
        ),
        (
            "short_decimal",
            set(&mut |r| f64::from(r.next_int_bound(1_000).unwrap()) / 100.0),
        ),
        ("position", set(&mut |r| (r.next_double() - 0.5) * 60_000.0)),
        ("tiny", set(&mut |r| r.next_double() * 1.0e-5)),
    ];
    for (name, values) in &cases {
        let mut hash = SEED;
        for &value in values {
            hash = fnv(hash, &double_to_string(value));
            hash = fnv(hash, &float_to_string(value as f32));
            hash = fnv(hash, &format_fixed(value, 2));
        }
        for (kind, text) in [
            ("double", double_to_string as fn(f64) -> String),
            ("float", |value| float_to_string(value as f32)),
        ] {
            let mut best = f64::MAX;
            for _ in 0..40 {
                let start = Instant::now();
                for &value in values {
                    black_box(text(black_box(value)));
                }
                best = best.min(start.elapsed().as_nanos() as f64 / values.len() as f64);
            }
            println!("{name}/{kind} {best:.2} ns hash={hash:016x}");
        }
    }
}
