//! `NearestItemSensor` for a crowd of mobs around drops, headless and without
//! game data: `cargo run --profile fast -p horizon-gameplay --example
//! nearest_item_bench`. The sight clip is a bare voxel walk over a grid, which
//! is cheaper than the game's (no block shapes). Prints ns per sensor scan,
//! clips per scan and a hash of the answers, which two builds must agree on.
use horizon_client_lib::{entities::ItemEntity, items::ItemStack};
use horizon_core::{
    geometry::{Aabb, Vec3, traverse_blocks},
    random::{EntityRandom, LegacyRandom, RandomSource},
};
use horizon_gameplay::nearest_item::nearest_visible;
use std::{
    cell::Cell,
    hash::{DefaultHasher, Hash, Hasher},
    hint::black_box,
    time::Instant,
};

const SIZE: i32 = 64;
const MOBS: usize = 40;
const SAMPLES: usize = 9;

fn item(position: Vec3) -> ItemEntity {
    ItemEntity {
        attachment_lifetime: Default::default(),
        fall_distance: 0.0,
        random: EntityRandom::own(LegacyRandom::new(0)),
        rotation: [0.0, 0.0],
        join: Default::default(),
        section_order: 0,
        health: 5,
        fire_ticks: 0,
        id: 1,
        stack: ItemStack::new("minecraft:golden_sword", 1),
        thrower: None,
        target: None,
        position,
        previous: position,
        velocity: Vec3::ZERO,
        on_ground: true,
        support: Default::default(),
        age: 0,
        pickup_delay: 0,
        bob_offset: 0.0,
        ticks: 0,
        needs_sync: false,
        stuck: Vec3::ZERO,
        was_touching_water: false,
        no_gravity: false,
        vertical_collision: false,
        horizontal_collision: false,
        size_answer: None,
    }
}

fn main() {
    let mut random = LegacyRandom::new(42);
    let mut below = |n: f64| random.next_double() * n;
    // A floor with a pillar on one column in 24.
    let mut solid = vec![false; (SIZE * SIZE) as usize];
    for column in &mut solid {
        *column = below(24.0) < 1.0;
    }
    let mut spot = || Vec3::new(8.0 + below(48.0), 1.0, 8.0 + below(48.0));
    let mobs: Vec<_> = (0..MOBS).map(|_| spot()).collect();
    for drops in [4, 32, 128] {
        let items: Vec<_> = (0..drops).map(|_| item(spot())).collect();
        let clips = Cell::new(0u64);
        let scan = |at: Vec3| {
            let eye = Vec3::new(at.x, at.y + 1.79, at.z);
            let half = Vec3::new(0.3, 0.0, 0.3);
            let bounds = Aabb::new(
                Vec3::new(at.x - half.x, at.y, at.z - half.z),
                Vec3::new(at.x + half.x, at.y + 1.95, at.z + half.z),
            );
            nearest_visible(
                &items,
                bounds,
                at,
                |e| &*e.stack.item == "minecraft:golden_sword",
                |to| {
                    clips.set(clips.get() + 1);
                    traverse_blocks(eye, to, 256, |p| {
                        (p.y < 1 || solid[(p.x * SIZE + p.z) as usize]).then_some(())
                    })
                    .unwrap()
                    .is_none()
                },
            )
        };
        let mut hash = DefaultHasher::new();
        for &at in &mobs {
            scan(at).map(|(j, d)| (j, d.to_bits())).hash(&mut hash);
        }
        let per_scan = clips.get() as f64 / MOBS as f64;
        let rounds = 40_000 / drops;
        let mut samples: Vec<f64> = (0..SAMPLES)
            .map(|_| {
                let start = Instant::now();
                for _ in 0..rounds {
                    for &at in &mobs {
                        black_box(scan(black_box(at)));
                    }
                }
                start.elapsed().as_nanos() as f64 / (rounds * MOBS) as f64
            })
            .collect();
        samples.sort_unstable_by(f64::total_cmp);
        println!(
            "{drops} drops: {:.0} ns/scan (median of {SAMPLES}), {per_scan:.1} clips, hash {:016x}",
            samples[SAMPLES / 2],
            hash.finish()
        );
    }
}
