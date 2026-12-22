//! The state a jukebox is placed in.
use super::{PlaceContext, PlacementSource};
use crate::level::BlockPos;
use crate::level::tests::{World, fixture};
use horizon_core::geometry::{Direction, Vec3};

/// `JukeboxBlock.getStateForPlacement`: a jukebox put under a container plays a playlist from the
/// start, without waiting for the block above to change.
#[test]
#[ignore = "daily"]
fn a_jukebox_placed_under_a_chest_is_in_playlist_mode() {
    let f = fixture();
    let ground = BlockPos::new(0, 0, 0);
    let above = BlockPos::new(0, 2, 0);
    let chest = |kind| [("facing", "north"), ("type", kind)];
    for (over, playlist) in [
        (None, "false"),
        (Some("single"), "true"),
        (Some("left"), "false"),
    ] {
        let mut w = World::new(f);
        w.floor(0, 2, "stone");
        if let Some(kind) = over {
            let state = w.id("chest", &chest(kind));
            w.put(above, state);
            w.level.containers.insert(above);
        }
        let jukebox = w.id(
            "jukebox",
            &[("has_record", "false"), ("playlist_mode", "false")],
        );
        let ctx = PlaceContext {
            clicked_pos: ground,
            face: Direction::Up,
            hit: Vec3::new(0.5, 1.0, 0.5),
            inside: false,
            source: PlacementSource::Player {
                yaw: 0.0,
                pitch: 0.0,
                sneaking: false,
            },
            item: "minecraft:jukebox".into(),
            can_use_game_master_blocks: false,
        };
        let block = w.b().block(jukebox);
        let placed = w
            .b()
            .state_for_placement(&mut w.level, &mut w.ticks, block, &ctx)
            .unwrap();
        let placed = f.registry.state(placed).unwrap();
        assert_eq!(placed.name, "minecraft:jukebox");
        assert_eq!(
            placed.properties["playlist_mode"], playlist,
            "under a chest: {over:?}"
        );
    }
}
