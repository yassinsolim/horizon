//! `RedstoneTorchBlock.RECENT_TOGGLES`: when the level's redstone torches last turned off.
use horizon_core::{fast_hash::FxHashMap, position::BlockPos};
use std::collections::VecDeque;

/// How long a toggle counts (`RedstoneTorchBlock.RECENT_TOGGLE_TIMER`).
const RECENT: i64 = 60;

/// Up to this many toggles a search is cheaper than keeping counts, which a level that lends its
/// toggles to tick regions would have to build again each tick.
const SEARCHED: usize = 512;

/// The toggles in the order they were made. Vanilla keeps a plain list per level, shifts it for
/// every toggle that ages out and searches it for every torch, which is quadratic in the number
/// of torches on clocks; the queue and the counts give the same answers without either.
#[derive(Default)]
pub struct TorchToggles {
    entries: VecDeque<(BlockPos, i64)>,
    /// How many of `entries` each position has, from the first question about a long queue on;
    /// positions without any are not in it.
    counts: Option<FxHashMap<BlockPos, u32>>,
}

impl TorchToggles {
    pub fn push(&mut self, pos: BlockPos, time: i64) {
        self.entries.push_back((pos, time));
        if let Some(counts) = &mut self.counts {
            *counts.entry(pos).or_default() += 1;
        }
    }

    /// Drop the oldest toggles while they are out of date at `now`. As in vanilla, one that
    /// still counts keeps those after it, whatever their times.
    pub fn expire(&mut self, now: i64) {
        while let Some(&(pos, when)) = self.entries.front()
            && now - when > RECENT
        {
            self.entries.pop_front();
            if let Some(counts) = &mut self.counts
                && let Some(count) = counts.get_mut(&pos)
            {
                *count -= 1;
                if *count == 0 {
                    counts.remove(&pos);
                }
            }
        }
    }

    /// The toggles of the torch at `pos`.
    pub fn count(&mut self, pos: BlockPos) -> usize {
        if self.counts.is_none() && self.entries.len() <= SEARCHED {
            return self.entries.iter().filter(|(p, _)| *p == pos).count();
        }
        let counts = self.counts.get_or_insert_with(|| {
            let mut counts = FxHashMap::default();
            for (pos, _) in &self.entries {
                *counts.entry(*pos).or_default() += 1;
            }
            counts
        });
        counts.get(&pos).map_or(0, |&count| count as usize)
    }

    /// Take out the toggles that `region_of` places in a region, giving `push` each with its
    /// region, in their order.
    pub fn lend(
        &mut self,
        region_of: impl Fn(&BlockPos) -> Option<usize>,
        mut push: impl FnMut(usize, BlockPos, i64),
    ) {
        self.counts = None;
        self.entries.retain(|&(pos, time)| {
            let region = region_of(&pos);
            if let Some(region) = region {
                push(region, pos, time);
            }
            region.is_none()
        });
    }

    /// `other`'s toggles after these.
    pub fn append(&mut self, mut other: TorchToggles) {
        self.counts = None;
        self.entries.append(&mut other.entries);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against vanilla's list: any mix of toggles, ageing and region ticks (which leave the
    /// times out of order) answers alike.
    #[test]
    fn toggles_answer_like_vanillas_list() {
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = |bound: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % bound
        };
        let mut toggles = TorchToggles::default();
        let mut list: Vec<(BlockPos, i64)> = Vec::new();
        let mut now = 0i64;
        let (mut burned_out, mut searched, mut counted) = (0, 0, 0);
        for _ in 0..20_000 {
            let pos = BlockPos::new(next(200) as i32, 5, 0);
            match next(40) {
                0..12 => {
                    toggles.push(pos, now);
                    list.push((pos, now));
                }
                12 => {
                    // Two regions take 80 torches each and the level keeps 40.
                    let region_of = |p: &BlockPos| (p.x < 160).then_some(p.x as usize / 80);
                    let mut regions = [TorchToggles::default(), TorchToggles::default()];
                    toggles.lend(region_of, |r, pos, time| regions[r].push(pos, time));
                    assert_eq!(toggles.count(BlockPos::new(0, 5, 0)), 0);
                    regions.into_iter().for_each(|r| toggles.append(r));
                    // Stable, so each keeps its order: the level's own first.
                    list.sort_by_key(|(p, _)| region_of(p));
                }
                13 => {
                    now += next(4) as i64;
                    toggles.expire(now);
                    while list.first().is_some_and(|(_, when)| now - when > 60) {
                        list.remove(0);
                    }
                }
                _ => {}
            }
            let count = list.iter().filter(|(p, _)| *p == pos).count();
            assert_eq!(toggles.count(pos), count);
            burned_out += usize::from(count >= 8);
            if list.len() > SEARCHED {
                counted += 1;
            } else {
                searched += 1;
            }
        }
        assert!(burned_out > 0, "the mix reaches vanilla's limit of eight");
        assert!(searched > 0 && counted > 0, "short and long lists");
    }
}
