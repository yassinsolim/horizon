//! `/swing`.
use super::entity::{EntityHost, EntityRef, holder, num};
use super::host::{R, int};
use horizon_client::{
    command::{Arg, Context},
    first_person::{Hand, SwingAnimation},
    scoreboard_cmd::Tracker,
    text::Text,
};

/// What `/swing` needs from the game.
pub trait SwingHost: EntityHost {
    /// The entity the command source implies when no target is named.
    fn implied_entity(&self) -> R<EntityRef>;
    /// `LivingEntity.swing(hand, animation, true)`; false for an entity that is not living.
    fn swing_entity(&mut self, entity: EntityRef, hand: Hand, animation: SwingAnimation) -> bool;
}

/// `/swing [<targets>] [mainhand|offhand] [<animation>] [<duration>]`.
pub fn swing(host: &mut dyn SwingHost, ctx: &Context) -> R<i32> {
    let targets = if ctx.get("targets").is_some() {
        host.select_entities(ctx, "targets", false)?
    } else {
        vec![host.implied_entity()?]
    };
    let hand = if ctx.literals.iter().any(|l| l == "offhand") {
        Hand::Off
    } else {
        Hand::Main
    };
    let animation = SwingAnimation {
        kind: match ctx.get("animation") {
            Some(Arg::Str(kind)) if kind == "none" => 0,
            Some(Arg::Str(kind)) if kind == "stab" => 2,
            _ => SwingAnimation::DEFAULT.kind,
        },
        duration: int(ctx, "duration").unwrap_or(SwingAnimation::DEFAULT.duration),
    };
    let mut tracker = Tracker::default();
    for t in targets {
        if !host.swing_entity(t, hand, animation) {
            continue;
        }
        let h = holder(host.entity_name(t));
        tracker.mark(&h);
    }
    let (message, total) = tracker.message(
        false,
        Some(host.error("commands.swing.failed.notliving", &[])),
        |h, _| {
            Text::translate(
                "commands.swing.success.single",
                std::slice::from_ref(&h.text),
            )
        },
        |c, _| Text::translate("commands.swing.success.multiple", &[num(c)]),
    )?;
    host.feedback(message);
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_client::command::{CommandError, Registries, vanilla};

    /// One living entity, which notes how it was told to swing.
    #[derive(Default)]
    struct Host {
        swung: Option<(bool, u8, i32)>,
    }
    const ENTITY: EntityRef = EntityRef { kind: 0, id: 0 };

    impl super::super::host::CommandHost for Host {
        fn error(&self, key: &str, _: &[&dyn std::fmt::Display]) -> CommandError {
            CommandError::tr(key, &[])
        }
        fn feedback(&mut self, _: Text) {}
        fn feedback_unbroadcast(&mut self, _: Text) {}
    }
    impl EntityHost for Host {
        fn select_entities(&mut self, _: &Context, _: &str, _: bool) -> R<Vec<EntityRef>> {
            Ok(vec![ENTITY])
        }
        fn entity_name(&self, _: EntityRef) -> Text {
            Text::literal("Pig")
        }
        fn entity_position(&self, _: EntityRef) -> Option<[f64; 3]> {
            None
        }
        fn position_arg(&self, _: &Context, _: &str) -> Option<[f64; 3]> {
            None
        }
        fn source_position(&self) -> [f64; 3] {
            [0.0; 3]
        }
    }
    impl SwingHost for Host {
        fn implied_entity(&self) -> R<EntityRef> {
            Ok(ENTITY)
        }
        fn swing_entity(&mut self, _: EntityRef, hand: Hand, animation: SwingAnimation) -> bool {
            self.swung = Some((hand == Hand::Off, animation.kind, animation.duration));
            true
        }
    }

    #[test]
    fn the_hand_animation_and_duration_reach_the_entity() {
        // The off hand, `SwingAnimationType`'s id (none 0, whack 1, stab 2) and the ticks.
        for (input, expected) in [
            ("swing", (false, 1, 6)),
            ("swing @s", (false, 1, 6)),
            ("swing @s offhand", (true, 1, 6)),
            ("swing @s mainhand none", (false, 0, 6)),
            ("swing @s offhand stab 40", (true, 2, 40)),
            ("swing @s mainhand whack 2s", (false, 1, 40)),
        ] {
            let registries = Registries {
                permission: 4,
                ..Default::default()
            };
            let parsed = vanilla::dispatcher().parse(input, &registries);
            let mut host = Host::default();
            assert_eq!(swing(&mut host, &parsed.context).ok(), Some(1), "{input}");
            assert_eq!(host.swung, Some(expected), "{input}");
        }
    }
}
