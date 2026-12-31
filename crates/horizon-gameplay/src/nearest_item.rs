//! `NearestItemSensor`: the dropped item a piglin or an allay goes for.
use horizon_client::entities::ItemEntity;
use horizon_core::geometry::{Aabb, Vec3};

/// `NearestItemSensor.doTick`: the index and squared distance of the nearest
/// item in the body's box grown by (32, 16, 32), under 32 blocks away, that
/// the body `wants` and `sees` (asked with the item's eye position).
///
/// Vanilla sorts the items by distance and stops at the first visible one.
/// This keeps the nearest seen so far instead: the same item, the first in
/// the list on a tie, with no sort and no sight clip for an item that is no
/// nearer than one already seen.
pub fn nearest_visible(
    dropped: &[ItemEntity],
    bounds: Aabb,
    position: Vec3,
    wants: impl Fn(&ItemEntity) -> bool,
    sees: impl Fn(Vec3) -> bool,
) -> Option<(usize, f64)> {
    let area = bounds.inflate(Vec3::new(32.0, 16.0, 32.0));
    let mut best: Option<(usize, f64)> = None;
    for (j, e) in dropped.iter().enumerate() {
        let d = e.position.distance_squared(position);
        if d >= best.map_or(32.0 * 32.0, |(_, nearest)| nearest)
            || !area.intersects(e.bounds())
            || !wants(e)
        {
            continue;
        }
        let eye = Vec3::new(
            e.position.x,
            e.position.y + ItemEntity::EYE_HEIGHT,
            e.position.z,
        );
        if sees(eye) {
            best = Some((j, d));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_client::items::ItemStack;
    use std::cell::Cell;

    fn item(x: f64, y: f64) -> ItemEntity {
        let position = Vec3::new(x, y, 0.0);
        ItemEntity {
            attachment_lifetime: Default::default(),
            fall_distance: 0.0,
            random: horizon_core::random::EntityRandom::own(
                horizon_core::random::LegacyRandom::new(0),
            ),
            rotation: [0.0, 0.0],
            join: Default::default(),
            section_order: 0,
            health: 5,
            fire_ticks: 0,
            id: 1,
            stack: ItemStack::new("minecraft:gold_ingot", 1),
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

    /// A body 0.6 wide and 1.95 tall standing at the origin.
    fn nearest(items: &[ItemEntity], sees: impl Fn(Vec3) -> bool) -> Option<(usize, f64)> {
        let body = Aabb::new(Vec3::new(-0.3, 0.0, -0.3), Vec3::new(0.3, 1.95, 0.3));
        nearest_visible(items, body, Vec3::ZERO, |_| true, sees)
    }

    #[test]
    fn the_nearest_item_in_sight_wins_and_a_tie_goes_to_the_first() {
        let items = [
            item(9.0, 0.0),
            item(2.0, 0.0),
            item(-5.0, 0.0),
            item(5.0, 0.0),
        ];
        // The item two blocks away is behind a wall.
        assert_eq!(nearest(&items, |at| at.x != 2.0), Some((2, 25.0)));
        assert_eq!(nearest(&items, |_| false), None);
    }

    /// `getBoundingBox().inflate(32.0, 16.0, 32.0)`: the box ends 16 below the
    /// feet and 16 above the head, short of the 32 block radius.
    #[test]
    fn an_item_past_sixteen_blocks_up_or_down_is_not_sensed() {
        for (y, sensed) in [(-16.2, true), (-16.3, false), (17.9, true), (18.0, false)] {
            assert_eq!(nearest(&[item(0.0, y)], |_| true).is_some(), sensed, "{y}");
        }
        assert!(nearest(&[item(31.9, 0.0)], |_| true).is_some());
        assert!(nearest(&[item(32.0, 0.0)], |_| true).is_none());
    }

    #[test]
    fn a_pile_behind_the_nearest_item_costs_one_sight_clip() {
        let items: Vec<_> = (1..=30).map(|x| item(f64::from(x), 0.0)).collect();
        let clips = Cell::new(0);
        let sees = |_| {
            clips.set(clips.get() + 1);
            true
        };
        assert_eq!(nearest(&items, sees), Some((0, 1.0)));
        assert_eq!(clips.get(), 1);
    }
}
