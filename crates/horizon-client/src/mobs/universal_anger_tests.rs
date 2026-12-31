//! `ResetUniversalAngerTargetGoal` as the mobs register it: with the
//! `universal_anger` rule on `HurtByTargetGoal.canUse` refuses a player, so
//! only that goal makes a hit mob angry at the players.
use super::super::world::{test_player, with_built_test_world};
use super::*;
use horizon_core::geometry::Vec3;
use std::sync::Arc;

#[test]
#[ignore = "daily"]
fn neutral_mobs_hit_by_a_player_fight_back_under_universal_anger() {
    let mut bystander = {
        let mut kind = crate::mobs::sensor_scan_tests::kind();
        Arc::make_mut(&mut kind).species = Species::ZombifiedPiglin;
        Mob::new(2, kind, Vec3::new(4.5, 64.0, 4.5), 0.0)
    };
    bystander.ai.target = None;
    let others = [bystander.seen(None, &crate::items::Items::empty())];
    let mut out = Vec::new();
    let ran = with_built_test_world(
        &others,
        |world, registry| {
            let stone = registry.default_state("minecraft:stone").unwrap();
            for cx in -1..=0 {
                for cz in -1..=0 {
                    world
                        .chunks
                        .insert((cx, cz), Arc::new(crate::chunk::Chunk::empty(cx, cz)));
                }
            }
            for x in -8..=8 {
                for z in -8..=8 {
                    world.set(x, 63, z, stone).unwrap();
                }
            }
        },
        |w, types| {
            for id in ["enderman", "polar_bear", "zombified_piglin"] {
                let kind = Arc::new(types.types[&*format!("minecraft:{id}")].clone());
                let mut m = Mob::new(1, kind, Vec3::new(0.5, 64.0, 0.5), 0.0);
                crate::mobs::ai::register(&mut m);
                m.on_ground = true;
                m.age = 1;
                m.ai.last_hurt_by = Some(Who::Player);
                m.ai.last_hurt_by_time = 1;
                let mut world = w.clone();
                world.universal_anger = true;
                world.player = Some(test_player(Vec3::new(4.5, 64.0, 0.5)));
                let mut test_level = crate::health::TestLevel::new(0);
                let mut events = Vec::new();
                let mut fights_back = false;
                for _ in 0..200 {
                    let level = &mut test_level.level();
                    crate::mobs::ai::tick(&mut m, &world, level, &mut events);
                    fights_back |= m.ai.target == Some(Who::Player);
                }
                let called = events.iter().any(|e| {
                    matches!(
                        e,
                        crate::mobs::MobEvent::PiglinAlertTarget(a)
                            if a.mob == 2 && a.target.is_none()
                    )
                });
                out.push((id, fights_back, called));
            }
        },
    );
    if !ran {
        return;
    }
    // Only the zombified piglin's goal has `alertOthersOfSameType`.
    assert_eq!(
        out,
        [
            ("enderman", true, false),
            ("polar_bear", true, false),
            ("zombified_piglin", true, true),
        ]
    );
}

/// `PolarBear.tick`'s `updatePersistentAnger` names the target
/// (`setPersistentAngerTarget`), which `angry_at` saves.
#[test]
#[ignore = "daily"]
fn a_polar_bear_names_whom_it_is_angry_at() {
    let mut out = Vec::new();
    let ran = with_built_test_world(
        &[],
        |_, _| {},
        |w, types| {
            let kind = Arc::new(types.types["minecraft:polar_bear"].clone());
            let mut m = Mob::new(1, kind, Vec3::new(0.5, 64.0, 0.5), 0.0);
            let mut world = w.clone();
            world.player = Some(test_player(Vec3::new(4.5, 64.0, 0.5)));
            m.ai.target = Some(Who::Player);
            crate::mobs::polar_bear::ai_step(&mut m, &world);
            out.push((m.extra.angry_at, m.extra.anger >= 400));
            crate::mobs::polar_bear::forgive_dead_player(&mut m);
            out.push((m.extra.angry_at, m.extra.anger >= 400));
        },
    );
    if !ran {
        return;
    }
    assert_eq!(out, [(Some(Who::Player), true), (None, false)]);
}
