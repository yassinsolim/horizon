//! The water a landing falling block takes into itself.
use crate::level::tests::{World, fixture};
use crate::level::{BlockPos, falling::Landing};

/// `FallingBlockEntity.tick` asks `isSourceOfType(Fluids.WATER)`: scaffolding that lands in
/// flowing water stands dry, in a source it is waterlogged.
#[test]
#[ignore = "daily"]
fn a_landing_block_is_waterlogged_by_a_source_only() {
    let f = fixture();
    for (level, waterlogged) in [("0", "true"), ("3", "false"), ("8", "false")] {
        let mut w = World::new(f);
        w.floor(0, 2, "stone");
        let pos = BlockPos::new(0, 1, 0);
        let water = w.id("water", &[("level", level)]);
        w.put(pos, water);
        let falling = w.id(
            "scaffolding",
            &[
                ("bottom", "false"),
                ("distance", "7"),
                ("waterlogged", "false"),
            ],
        );
        let landing =
            w.b()
                .falling_block_landed(&mut w.level, &mut w.ticks, pos, falling, false, false);
        let Landing::Placed(placed) = landing else {
            panic!("water[level={level}]: {landing:?}");
        };
        let placed = f.registry.state(placed).unwrap();
        assert_eq!(placed.name, "minecraft:scaffolding");
        assert_eq!(
            placed.properties["waterlogged"], waterlogged,
            "water[level={level}]"
        );
    }
}
