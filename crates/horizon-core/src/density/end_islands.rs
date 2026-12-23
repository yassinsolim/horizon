use super::*;
use crate::{
    noise::SimplexNoise,
    random::{LegacyRandom, RandomSource},
};
use std::{
    ops::RangeInclusive,
    sync::atomic::{AtomicU64, Ordering},
};

/// The table of remembered tiles is this many tiles wide and deep (a power of two).
const TABLE_SIDE: i32 = 32;

/// Java Edition 26.3's outer End island density. The center island is supplied
/// by the surrounding terrain graph, rather than by this sampler.
#[derive(Clone, Debug)]
pub struct EndIslandSampler {
    noise: SimplexNoise,
    /// Which island cells hold an island, by 4-by-4 tile. Every sample asks for the 25-by-25
    /// cells around it, and a cell is 16 blocks wide, so nearby samples ask for the same cells.
    ///
    /// An entry is, from its low bits: 16 "known" bits, 16 "is an island" bits, then the tile's
    /// x and z above the bits its slot implies. Cells depend on the seed alone and an entry is
    /// one word, so a race between workers can only forget a cell, never make one wrong.
    tiles: Arc<[AtomicU64]>,
}
impl EndIslandSampler {
    pub fn new(world_seed: i64) -> Self {
        let mut random = LegacyRandom::new(world_seed);
        random.consume_count(17_292);
        Self {
            noise: SimplexNoise::with_skipped_offsets(&mut random, true),
            tiles: (0..TABLE_SIDE * TABLE_SIDE)
                .map(|_| AtomicU64::new(0))
                .collect(),
        }
    }
    /// Which of the four cells from `z` along hold an island, as bits.
    fn row_islands(&self, x: i32, z: i32) -> u16 {
        let zs = [z, z + 1, z + 2, z + 3];
        let noise = self.noise.get2_row(f64::from(x), zs.map(f64::from));
        let mut islands = 0;
        for (cell, (z, noise)) in zs.into_iter().zip(noise).enumerate() {
            let outer = i64::from(x) * i64::from(x) + i64::from(z) * i64::from(z) > 4096;
            islands |= u16::from(outer && noise < -0.9) << cell;
        }
        islands
    }
    /// The islands among a tile's `wanted` cells (bit `x * 4 + z`). Only rows no earlier
    /// call asked for evaluate the noise.
    fn tile_islands(&self, tile_x: i32, tile_z: i32, wanted: u16) -> u16 {
        // Tiles past 67 million blocks do not fit the tag and are not remembered.
        let tag = i16::try_from(tile_x.div_euclid(TABLE_SIDE))
            .ok()
            .zip(i16::try_from(tile_z.div_euclid(TABLE_SIDE)).ok())
            .map(|(x, z)| u64::from(x as u16) | u64::from(z as u16) << 16);
        let slot = tile_x.rem_euclid(TABLE_SIDE) * TABLE_SIDE + tile_z.rem_euclid(TABLE_SIDE);
        let slot = &self.tiles[slot as usize];
        let entry = slot.load(Ordering::Relaxed);
        let (mut known, mut islands) = if tag == Some(entry >> 32) {
            (entry as u16, (entry >> 16) as u16)
        } else {
            (0, 0)
        };
        if wanted & !known != 0 {
            for row in 0..4 {
                let cells = 0xF << (row * 4);
                if wanted & !known & cells != 0 {
                    known |= cells;
                    islands |= self.row_islands(tile_x * 4 + row, tile_z * 4) << (row * 4);
                }
            }
            if let Some(tag) = tag {
                let entry = tag << 32 | u64::from(islands) << 16 | u64::from(known);
                slot.store(entry, Ordering::Relaxed);
            }
        }
        islands & wanted
    }
    /// Visits every island in the ranges with its falloff. The order is by tile: heights take
    /// a maximum, which does not depend on it.
    fn for_each_island(
        &self,
        xs: RangeInclusive<i32>,
        zs: RangeInclusive<i32>,
        mut visit: impl FnMut(i32, i32, f32),
    ) {
        // The range's part of a tile, as its first cell and the count of cells after its last.
        let part = |range: &RangeInclusive<i32>, tile: i32| {
            let first = (range.start() - tile * 4).max(0);
            let after = (tile * 4 + 3 - range.end()).max(0);
            (first, after)
        };
        for tile_x in xs.start() >> 2..=xs.end() >> 2 {
            let (first, after) = part(&xs, tile_x);
            let columns = (u16::MAX << (first * 4)) & (u16::MAX >> (after * 4));
            for tile_z in zs.start() >> 2..=zs.end() >> 2 {
                let (first, after) = part(&zs, tile_z);
                let row = (0xF << first) & (0xF >> after);
                let mut islands = self.tile_islands(tile_x, tile_z, columns & (row * 0x1111));
                while islands != 0 {
                    let cell = islands.trailing_zeros() as i32;
                    islands &= islands - 1;
                    let (x, z) = (tile_x * 4 + cell / 4, tile_z * 4 + cell % 4);
                    let scale = ((x as f32).abs() * 3439.0 + (z as f32).abs() * 147.0) % 13.0 + 9.0;
                    visit(x, z, scale);
                }
            }
        }
    }
    /// `EndIslandFunction.getHeightValue`: one island's height at an offset in half cells.
    fn island_height(dx: i32, dz: i32, scale: f32) -> f32 {
        let (dx, dz) = (dx as f32, dz as f32);
        let height = 100.0 - ((dx * dx + dz * dz) as f64).sqrt() as f32 * scale;
        super::arithmetic::java_min(super::arithmetic::java_max(height, -100.0), 80.0)
    }
    fn height(&self, x: i32, z: i32) -> f32 {
        // These divisions and remainders truncate toward zero, including for
        // negative coordinates. They are not block/chunk floor conversions.
        let center_x = x / 2;
        let center_z = z / 2;
        let mut height = -100.0;
        self.for_each_island(
            center_x - 12..=center_x + 12,
            center_z - 12..=center_z + 12,
            |island_x, island_z, scale| {
                let dx = x % 2 - (island_x - center_x) * 2;
                let dz = z % 2 - (island_z - center_z) * 2;
                height = super::arithmetic::java_max(height, Self::island_height(dx, dz, scale));
            },
        );
        height
    }
    // Nearby volume columns visit overlapping 25-by-25 island neighborhoods.
    // Collect the eligible islands once.
    // Larger or coordinate-wrapping volumes keep the scalar evaluation path.
    fn volume_islands(&self, volume: DensityVolume) -> Option<Vec<(i32, i32, f32)>> {
        let sizes = volume.sizes();
        if sizes[0] * sizes[2] < 4 {
            return None;
        }
        let minimum = volume.minimum();
        let steps = volume.steps();
        let end = |axis: usize| {
            i32::try_from(
                i64::from(minimum[axis]) + (sizes[axis] - 1) as i64 * i64::from(steps[axis]),
            )
            .ok()
        };
        let first_x = minimum[0] / 8 / 2 - 12;
        let first_z = minimum[2] / 8 / 2 - 12;
        let last_x = end(0)? / 8 / 2 + 12;
        let last_z = end(2)? / 8 / 2 + 12;
        if last_x - first_x >= 64 || last_z - first_z >= 64 {
            return None;
        }
        let mut islands = Vec::new();
        self.for_each_island(first_x..=last_x, first_z..=last_z, |x, z, scale| {
            islands.push((x, z, scale));
        });
        Some(islands)
    }
    fn density_from_islands(x: i32, z: i32, islands: &[(i32, i32, f32)]) -> f32 {
        let x = x / 8;
        let z = z / 8;
        let center_x = x / 2;
        let center_z = z / 2;
        let mut height = -100.0;
        for &(island_x, island_z, scale) in islands {
            let offset_x = island_x - center_x;
            let offset_z = island_z - center_z;
            if !(-12..=12).contains(&offset_x) || !(-12..=12).contains(&offset_z) {
                continue;
            }
            let candidate = Self::island_height(x % 2 - offset_x * 2, z % 2 - offset_z * 2, scale);
            height = super::arithmetic::java_max(height, candidate);
        }
        (height - 8.0) / 128.0
    }
    fn density(&self, x: i32, z: i32) -> f32 {
        (self.height(x / 8, z / 8) - 8.0) / 128.0
    }
}
impl DensitySampler for EndIslandSampler {
    fn pointwise_inputs(&self) -> Option<Vec<&Arc<dyn DensitySampler>>> {
        Some(Vec::new())
    }
    fn sample_value(&self, _: &mut SamplerContext, position: [i32; 3]) -> Result<f32, SampleError> {
        Ok(self.density(position[0], position[2]))
    }
    fn sample_volume(
        &self,
        _: &mut SamplerContext,
        buffer: &mut [f32],
        volume: DensityVolume,
    ) -> Result<(), SampleError> {
        check_buffer(buffer, volume)?;
        let [sx, sy, sz] = volume.sizes();
        let islands = self.volume_islands(volume);
        for z in 0..sz {
            let block_z = volume.block(Axis::Z, z).unwrap();
            for x in 0..sx {
                let block_x = volume.block(Axis::X, x).unwrap();
                let value = match &islands {
                    Some(islands) => Self::density_from_islands(block_x, block_z, islands),
                    None => self.density(block_x, block_z),
                };
                let start = (z + x * sz) * sy;
                buffer[start..start + sy].fill(value);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `EndIslandFunction.getHeightValue`, written out cell by cell with no memory.
    fn reference(noise: &SimplexNoise, block_x: i32, block_z: i32) -> f32 {
        let (x, z) = (block_x / 8, block_z / 8);
        let mut height = -100.0_f32;
        for offset_x in -12..=12 {
            for offset_z in -12..=12 {
                let island_x = i64::from(x / 2 + offset_x);
                let island_z = i64::from(z / 2 + offset_z);
                if island_x * island_x + island_z * island_z > 4096
                    && noise.get2(island_x as f64, island_z as f64) < -0.9
                {
                    let scale =
                        ((island_x as f32).abs() * 3439.0 + (island_z as f32).abs() * 147.0) % 13.0
                            + 9.0;
                    let dx = (x % 2 - offset_x * 2) as f32;
                    let dz = (z % 2 - offset_z * 2) as f32;
                    let candidate = 100.0 - f64::from(dx * dx + dz * dz).sqrt() as f32 * scale;
                    height = height.max(candidate.clamp(-100.0, 80.0));
                }
            }
        }
        (height - 8.0) / 128.0
    }

    /// One sampler answers for places that share table slots (2048 blocks apart), that overlap
    /// in part, and that are too far out to remember, in an order that keeps replacing them.
    #[test]
    fn remembered_islands_never_change_a_sample() {
        for seed in [0, 12345, i64::MIN] {
            let sampler = EndIslandSampler::new(seed);
            let mut context = SamplerContext::default();
            for round in 0..3 {
                for base in [
                    [1500, -1500],
                    [1500 + 2048, -1500],
                    [1500, -1500 - 2048],
                    [1500 - 65_536 * 2048 / 4, -1500],
                    [-30_000_000, 29_999_999],
                    [67_108_864 - 100, -67_108_864 + 100],
                    [i32::MAX, i32::MIN],
                    [0, 0],
                ] {
                    for step in 0..6 {
                        let x = base[0].saturating_add(step * 37 + round * 90);
                        let z = base[1].saturating_sub(step * 53 - round * 70);
                        assert_eq!(
                            sampler
                                .sample_value(&mut context, [x, 0, z])
                                .unwrap()
                                .to_bits(),
                            reference(&sampler.noise, x, z).to_bits(),
                            "seed {seed}, x {x}, z {z}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn end_island_volumes_match_scalar_at_truncation_and_world_boundaries() {
        let cases = [
            ([5, 3, 5], [0, -64, 0], [4, 8, 4]),
            ([5, 3, 5], [1920, -64, 2240], [8, 8, 8]),
            ([5, 3, 5], [-2049, -64, 3071], [4, 8, 4]),
            ([5, 3, 5], [1023, -64, -1025], [1, 8, 1]),
            ([5, 3, 5], [30_000_000, 0, -30_000_000], [8, 1, 8]),
            ([5, 3, 5], [i32::MIN, 0, i32::MIN], [8, 1, 8]),
            ([5, 3, 5], [i32::MAX - 32, 0, i32::MAX - 32], [8, 1, 8]),
            // Also exercise wrapping, wide, sparse and single-column volumes.
            ([5, 3, 5], [i32::MAX - 12, 0, i32::MAX - 3], [8, 1, 8]),
            ([5, 3, 5], [4096, 0, -8192], [1024, 1, 1024]),
            ([2, 3, 2], [-4096, 0, 8192], [599, 1, 599]),
            ([1, 4, 1], [-15, 0, -17], [1, 1, 1]),
        ];
        for seed in [0, 12345, -1, i64::MIN, i64::MAX] {
            let sampler = EndIslandSampler::new(seed);
            let mut context = SamplerContext::default();
            let mut compare = |volume: DensityVolume| {
                let sentinel = 123.0_f32;
                let mut output = vec![sentinel; volume.size() + 1];
                sampler
                    .sample_volume(&mut context, &mut output, volume)
                    .unwrap();
                visit(volume, |index, position| {
                    let expected = sampler.sample_value(&mut context, position)?;
                    assert_eq!(
                        output[index].to_bits(),
                        expected.to_bits(),
                        "seed {seed}, position {position:?}, volume {volume:?}"
                    );
                    Ok(())
                })
                .unwrap();
                assert_eq!(output[volume.size()], sentinel);
                let mut short = vec![sentinel; volume.size() - 1];
                assert_eq!(
                    sampler.sample_volume(&mut context, &mut short, volume),
                    Err(DensityError::BufferTooShort.into())
                );
                assert!(short.iter().all(|&value| value == sentinel));
            };
            for (sizes, minimum, steps) in cases {
                compare(DensityVolume::new(sizes, minimum, steps).unwrap());
            }
            // Every signed remainder around both coordinate divisions, in a
            // neighborhood that straddles the central-island exclusion circle.
            for offset in -17..=17 {
                compare(
                    DensityVolume::new([5, 2, 5], [1024 + offset, -32, -offset], [3, 16, 5])
                        .unwrap(),
                );
            }
        }
        let sampler = EndIslandSampler::new(12345);
        assert!(
            sampler
                .volume_islands(DensityVolume::new([5, 2, 5], [-2049, 0, 3071], [4, 8, 4]).unwrap())
                .is_some()
        );
        for (sizes, minimum, steps) in [cases[7], cases[8], cases[10]] {
            assert!(
                sampler
                    .volume_islands(DensityVolume::new(sizes, minimum, steps).unwrap())
                    .is_none()
            );
        }
    }
}
