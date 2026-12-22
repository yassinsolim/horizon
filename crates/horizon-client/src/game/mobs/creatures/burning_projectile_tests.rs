//! `BlockState.onProjectileHit` of campfires, candles and TNT for a burning
//! projectile that is no arrow, and what `Projectile.mayInteract` keeps from it.
use super::*;
use horizon_client::arrows::{ArrowEvent, BlockReaction};

const POS: [i32; 3] = [4, 64, 4];

/// Puts the default state of `name` at `POS` with `properties` changed.
fn place(game: &mut Game<'_>, name: &str, properties: &[(&str, &str)]) {
    let registry = game.pack.assets.registry;
    let state = registry.default_state(name).unwrap();
    let mut state = registry.state(state).unwrap().clone();
    for &(key, value) in properties {
        state.properties.insert(key.into(), value.into());
    }
    let state = registry.id(&state).unwrap();
    game.world.set(POS[0], POS[1], POS[2], state).unwrap();
}

fn at_pos(game: &Game<'_>) -> horizon_world::chunk::BlockState {
    let state = game.world.block(POS[0], POS[1], POS[2]);
    game.pack.assets.registry.state(state).unwrap().clone()
}

fn is_lit(game: &Game<'_>) -> bool {
    at_pos(game).properties["lit"] == "true"
}

/// A blaze's fireball without its blaze, or the snowball it is when `fire_ticks` is 0.
fn hits(game: &mut Game<'_>, kind: ProjectileKind, fire_ticks: i32) {
    let mut p = Projectile::new(kind, Vec3::new(4.5, 65.5, 4.5), None);
    p.id = 77;
    p.fire_ticks = fire_ticks;
    let hit = Hit::Block {
        pos: POS,
        at: Vec3::new(4.5, 65.0, 4.5),
        face: [0, 1, 0],
    };
    game.projectile_hit(&p, hit).unwrap();
}

#[test]
#[ignore = "daily"]
fn a_burning_projectile_lights_campfires_candles_and_tnt() {
    let mut resources = None;
    let mut game = crate::game::game_tests::tests::server_game(&mut resources);
    for block in [
        "minecraft:campfire",
        "minecraft:soul_campfire",
        "minecraft:candle",
        "minecraft:candle_cake",
    ] {
        place(&mut game, block, &[("lit", "false")]);
        hits(&mut game, ProjectileKind::Snowball, 0);
        assert!(!is_lit(&game), "{block}: a cold snowball");
        hits(&mut game, ProjectileKind::Snowball, 20);
        assert!(is_lit(&game), "{block}: a burning snowball");
    }
    let drowned = [("lit", "false"), ("waterlogged", "true")];
    place(&mut game, "minecraft:campfire", &drowned);
    hits(&mut game, ProjectileKind::Snowball, 20);
    assert!(!is_lit(&game), "a campfire under water");

    place(&mut game, "minecraft:tnt", &[]);
    hits(&mut game, ProjectileKind::Snowball, 0);
    assert_eq!(at_pos(&game).name, "minecraft:tnt");
    hits(&mut game, ProjectileKind::Snowball, 20);
    assert_eq!(at_pos(&game).name, "minecraft:air", "the TNT is primed");
}

/// `AbstractCandleBlock.onProjectileHit` has no `mayInteract`; `CampfireBlock`'s has.
#[test]
#[ignore = "daily"]
fn outside_the_world_border_a_players_burning_arrow_lights_candles_only() {
    let mut resources = None;
    let mut game = crate::game::game_tests::tests::server_game(&mut resources);
    for (block, lights) in [("minecraft:candle", true), ("minecraft:campfire", false)] {
        place(&mut game, block, &[("lit", "true")]);
        let lit = game.world.block(POS[0], POS[1], POS[2]);
        place(&mut game, block, &[("lit", "false")]);
        game.border.set_center([1000.0, 1000.0]);
        game.border.set_size(100.0);
        game.arrow_event(
            Vec3::new(4.5, 65.0, 4.5),
            ArrowEvent::Block {
                pos: BlockPos::new(POS[0], POS[1], POS[2]),
                reaction: BlockReaction::Light(lit),
                owner: Some(Who::Player),
                guest: None,
            },
        );
        assert_eq!(is_lit(&game), lights, "{block}");
        game.border.set_center([0.0, 0.0]);
    }
}
