//! `NyliumBlock.randomTick` under what lies on it.
use crate::level::BlockPos;
use crate::level::tests::{World, fixture};

/// `LightEngine.getLightDampeningInto` asks the block above for its occlusion shape, which for
/// snow is its outline: one layer covers the whole nylium although a mob does not stand on it.
#[test]
#[ignore = "daily"]
fn nylium_under_any_depth_of_snow_turns_to_netherrack() {
    let mut w = World::new(fixture());
    let pos = BlockPos::new(4, 8, 4);
    let above = BlockPos::new(4, 9, 4);
    let nylium = w.id("crimson_nylium", &[]);
    let netherrack = w.id("netherrack", &[]);
    let cases = [
        (w.id("air", &[]), nylium),
        (w.id("glass", &[]), nylium),
        (w.id("oak_slab", &[("type", "top")]), nylium),
        (w.id("oak_slab", &[("type", "bottom")]), netherrack),
        (w.id("snow", &[("layers", "1")]), netherrack),
        (w.id("snow", &[("layers", "2")]), netherrack),
        (w.id("snow", &[("layers", "8")]), netherrack),
    ];
    for (over, expected) in cases {
        w.put(pos, nylium);
        w.put(above, over);
        w.b()
            .sim(&mut w.level, &mut w.ticks)
            .random_tick_block(nylium, pos);
        assert_eq!(w.get(pos), expected, "under state {over:?}");
    }
}
