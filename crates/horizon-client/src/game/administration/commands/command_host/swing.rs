use super::super::Target;
use super::entity::{entity_ref, target_of};
use crate::game::{Game, lan_actions::swing_packet};
use horizon_client::first_person::{Hand, SwingAnimation};
use horizon_gameplay::commands::{entity::EntityRef, host::R, swing::SwingHost};

impl SwingHost for Game<'_> {
    fn implied_entity(&self) -> R<EntityRef> {
        Ok(entity_ref(self.implied(false)?))
    }
    fn swing_entity(&mut self, entity: EntityRef, hand: Hand, animation: SwingAnimation) -> bool {
        let target = target_of(entity);
        match target {
            Target::Player | Target::Guest(_) => {
                self.for_player(target, |game| {
                    let before = game.swings_started;
                    game.swing_hand(hand, animation);
                    // The players around hear of the swing at the end of the tick, the
                    // swinging guest from here (`sendToSwingingEntity`).
                    if let (true, Some(c), Some(id)) = (
                        game.swings_started != before,
                        game.swing.current,
                        game.lan_acting_entity,
                    ) {
                        game.guest_packets
                            .push(swing_packet(id as i32, c.hand, c.animation));
                    }
                });
            }
            Target::Mob(id) => {
                if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                    // `startIfAble` may refuse it.
                    m.swing_hand_modified(hand == Hand::Off, animation);
                }
            }
            // An armor stand and the dragon are living too: they swing (invisibly).
            Target::Stand(_) | Target::Dragon(_) => {}
            _ => return false,
        }
        true
    }
}
