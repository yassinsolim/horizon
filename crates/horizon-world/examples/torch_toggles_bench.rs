//! Microbenchmark for `TorchToggles` (redstone torch burnout): `torches` torches on clocks, each
//! turning off every 10 ticks, against vanilla's plain list. `regions` also lends the toggles to
//! four tick regions and takes them back each tick. Needs no game data.
use horizon_core::position::BlockPos;
use horizon_world::level::torch_toggles::TorchToggles;
use std::{hint::black_box, time::Instant};

const TICKS: i64 = 400;
const PERIOD: i64 = 10;

fn region_of(pos: &BlockPos) -> Option<usize> {
    Some((pos.x >> 4 & 3) as usize)
}

/// The torches due at `time`: half its period after turning off, a torch turns on.
fn due(torches: i32, time: i64) -> impl Iterator<Item = (BlockPos, bool)> {
    (0..torches).filter_map(move |i| {
        let phase = (time + i64::from(i)) % PERIOD;
        (phase % (PERIOD / 2) == 0).then(|| (BlockPos::new(i % 256, 64, i / 256), phase == 0))
    })
}

fn list(torches: i32, regions: bool) -> usize {
    let mut toggles: Vec<(BlockPos, i64)> = Vec::new();
    let mut burned_out = 0;
    let mut tick = |toggles: &mut Vec<(BlockPos, i64)>, pos: BlockPos, off: bool, time: i64| {
        while toggles.first().is_some_and(|(_, when)| time - when > 60) {
            toggles.remove(0);
        }
        if off {
            toggles.push((pos, time));
        }
        let recent = toggles.iter().filter(|(p, _)| *p == pos).take(8).count();
        burned_out += usize::from(recent >= 8);
    };
    for time in 0..TICKS {
        if regions {
            let mut lent: [Vec<(BlockPos, i64)>; 4] = Default::default();
            for (pos, when) in toggles.extract_if(.., |(p, _)| region_of(p).is_some()) {
                lent[region_of(&pos).expect("extracted for its region")].push((pos, when));
            }
            for (pos, off) in due(torches, time) {
                let region = region_of(&pos).expect("every torch has a region");
                tick(&mut lent[region], pos, off, time);
            }
            lent.into_iter().for_each(|region| toggles.extend(region));
        } else {
            for (pos, off) in due(torches, time) {
                tick(&mut toggles, pos, off, time);
            }
        }
    }
    burned_out
}

fn counted(torches: i32, regions: bool) -> usize {
    let mut toggles = TorchToggles::default();
    let mut burned_out = 0;
    let mut tick = |toggles: &mut TorchToggles, pos: BlockPos, off: bool, time: i64| {
        toggles.expire(time);
        if off {
            toggles.push(pos, time);
        }
        burned_out += usize::from(toggles.count(pos) >= 8);
    };
    for time in 0..TICKS {
        if regions {
            let mut lent: [TorchToggles; 4] = Default::default();
            toggles.lend(region_of, |r, pos, when| lent[r].push(pos, when));
            for (pos, off) in due(torches, time) {
                let region = region_of(&pos).expect("every torch has a region");
                tick(&mut lent[region], pos, off, time);
            }
            lent.into_iter().for_each(|region| toggles.append(region));
        } else {
            for (pos, off) in due(torches, time) {
                tick(&mut toggles, pos, off, time);
            }
        }
    }
    burned_out
}

fn main() {
    for regions in [false, true] {
        for torches in [10, 100, 1_000, 4_000] {
            assert_eq!(list(torches, regions), counted(torches, regions));
            for round in 1..=5 {
                let time = |run: fn(i32, bool) -> usize| {
                    let start = Instant::now();
                    black_box(run(black_box(torches), regions));
                    start.elapsed().as_secs_f64() * 1e6 / TICKS as f64
                };
                let (old, new) = (time(list), time(counted));
                println!(
                    "regions {regions:5} torches {torches:5} round {round}: \
                     list {old:9.2} us/tick, counted {new:8.2} us/tick, {:.2}x",
                    old / new
                );
            }
        }
    }
}
