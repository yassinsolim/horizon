//! Ice that melts, brittle ice, and water that freezes or evaporates.
use super::*;

const POS: BlockPos = BlockPos::new(0, 1, 0);

/// What the level heard: game events by name, and the states that dropped their loot.
fn heard(w: &World) -> (Vec<&'static str>, Vec<BlockStateId>) {
    let mut events = Vec::new();
    let mut drops = Vec::new();
    for event in &w.level.events {
        match event {
            LevelEvent::GameEvent { event, .. } => events.push(*event),
            LevelEvent::DropResources { state, .. } => drops.push(*state),
            _ => {}
        }
    }
    (events, drops)
}

/// `LiquidBlock.shouldSpreadLiquid`: water placed beside blue ice becomes brittle ice; blue ice
/// above or below it does nothing.
#[test]
#[ignore = "daily"]
fn water_beside_blue_ice_freezes_into_brittle_ice() {
    for (offset, freezes) in [
        ((1, 0, 0), true),
        ((-1, 0, 0), true),
        ((0, 0, 1), true),
        ((0, 0, -1), true),
        ((0, 1, 0), false),
        ((0, -1, 0), false),
    ] {
        let mut w = world!();
        w.floor(0, 2, "stone");
        w.put(
            POS.offset(offset.0, offset.1, offset.2),
            w.id("blue_ice", &[]),
        );
        let water = w.id("water", &[]);
        w.set(POS, water);
        let expected = if freezes {
            w.b().default_of(w.b().named.brittle_ice)
        } else {
            water
        };
        assert_eq!(w.get(POS), expected, "blue ice at {offset:?}");
    }
}

/// `BrittleIceBlock.meltsInto` is air: mined over a solid block it leaves no water, as ice does.
#[test]
#[ignore = "daily"]
fn mined_brittle_ice_leaves_no_water() {
    for (name, left) in [("ice", "water[level=0]"), ("brittle_ice", "air[]")] {
        let mut w = world!();
        w.floor(0, 2, "stone");
        let ice = w.b().default_of(w.b().block(w.id(name, &[])));
        w.b()
            .ice_destroyed_by_player(&mut w.level, &mut w.ticks, POS, ice, false);
        assert_eq!(w.name(POS), left, "{name}");
    }
}

/// `IceBlock.melt` posts `BLOCK_DESTROY` before it changes the block, in the nether too.
#[test]
#[ignore = "daily"]
fn melting_ice_posts_its_destruction_in_every_dimension() {
    for (dimension, left) in [
        (Dimension::Overworld, "water[level=0]"),
        (Dimension::Nether, "air[]"),
    ] {
        let mut w = world!();
        w.level.dimension = dimension;
        w.put(POS, w.id("ice", &[]));
        w.level.block_light.insert(POS, 15);
        w.b().random_tick(&mut w.level, &mut w.ticks, POS);
        assert_eq!(w.name(POS), left, "{dimension:?}");
        let (events, drops) = heard(&w);
        assert_eq!(
            events.first(),
            Some(&"minecraft:block_destroy"),
            "{dimension:?}"
        );
        assert!(drops.is_empty(), "{dimension:?}");
    }
}

/// `IcicleBlock.randomTick`: a standing icicle that melts is destroyed with its drops.
#[test]
#[ignore = "daily"]
fn a_melting_standing_icicle_drops_itself() {
    let mut w = world!();
    w.floor(0, 2, "stone");
    let base = w.id(
        "icicle",
        &[("vertical_direction", "up"), ("thickness", "frustum")],
    );
    let tip = w.id(
        "icicle",
        &[("vertical_direction", "up"), ("thickness", "tip")],
    );
    w.put(POS, base);
    w.put(POS.offset(0, 1, 0), tip);
    w.level.block_light.insert(POS.offset(0, 1, 0), 15);
    w.b()
        .random_tick(&mut w.level, &mut w.ticks, POS.offset(0, 1, 0));
    assert_eq!(w.name(POS.offset(0, 1, 0)), "air[]");
    assert_eq!(heard(&w).1, vec![tip]);
}

/// `BucketItem.emptyContents` asks `isInValidBounds` before the water evaporates: above the
/// build height the nether refuses it too, and the bucket stays full.
#[test]
#[ignore = "daily"]
fn water_does_not_evaporate_outside_the_build_height() {
    let mut w = world!();
    w.level.dimension = Dimension::Nether;
    let top = w.level.max_y();
    for (y, emptied) in [(top - 1, true), (top, false)] {
        let pos = BlockPos::new(0, y, 0);
        let poured = w.b().bucket_empty(
            &mut w.level,
            &mut w.ticks,
            pos,
            None,
            BucketContent::Fluid(crate::fluid::FluidKind::Water),
            "minecraft:item.bucket.empty",
            false,
            false,
        );
        assert_eq!(poured, emptied.then_some(pos), "y {y}");
        assert_eq!(w.get(pos), w.b().air(), "y {y}");
    }
}
