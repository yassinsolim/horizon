//! What one copy of a [`Scoreboard`] changed, as operations another copy can take in (docs/server-levels.md#the-global-tick).
//!
//! With regions on, the server's board is the one the global tick holds. A region reads a snapshot of it and its
//! commands and players change the region's own copy; at the end of the region's tick [`diff`] finds what changed
//! since the snapshot and the global tick [`apply`]s it to its board. Two regions may change the same thing in one
//! tick, so each operation says how it changed, not only what it became:
//!
//! - a score is sent as how far it moved (`delta`): two regions that each add 1 to a score leave it 2 higher, and a
//!   region's `set` is the move from the value it read. Its lock, display and number format are the last writer's;
//! - an objective's, a team's and a display slot's settings are the last writer's, and so is which team a holder is on;
//! - a removal (an objective, a team, a score reset) wins over another region's change made in the same tick.
use super::{Objective, Scoreboard, Team};
use std::{
    cell::OnceCell,
    collections::{BTreeSet, HashMap},
};

/// One change to a board.
#[derive(Clone, Debug, PartialEq)]
pub enum BoardOp {
    /// An objective made, or its display name, render type, auto-update or number format changed.
    Objective(Objective),
    ObjectiveRemoved(String),
    /// A display slot shows `objective`, or nothing.
    Display {
        slot: String,
        objective: Option<String>,
    },
    /// The score of `holder` in `objective` moved by `delta` (from 0 when `created`: the score was missing). The
    /// other fields are set when they changed (always for a created score).
    Score {
        holder: String,
        objective: String,
        created: bool,
        delta: i32,
        locked: Option<bool>,
        display: Option<Option<super::Comp>>,
        number_format: Option<Option<super::NumberFormat>>,
    },
    ScoreReset {
        holder: String,
        objective: String,
    },
    /// A team made, or its settings changed: everything but its members, which are [`BoardOp::Member`]s.
    Team(Team),
    TeamRemoved(String),
    /// The holder is on `team` now, or on none.
    Member {
        holder: String,
        team: Option<String>,
    },
}

/// Whether two teams' settings are the same, members aside.
fn same_settings(a: &Team, b: &Team) -> bool {
    a.name == b.name
        && a.display_name == b.display_name
        && a.color == b.color
        && a.allow_friendly_fire == b.allow_friendly_fire
        && a.see_friendly_invisibles == b.see_friendly_invisibles
        && a.prefix == b.prefix
        && a.suffix == b.suffix
        && a.nametag_visibility == b.nametag_visibility
        && a.death_message_visibility == b.death_message_visibility
        && a.collision_rule == b.collision_rule
}

/// The teams of a board, for looking up many of them. Two copies of a board mostly hold the same teams at the
/// same places, so the map of their names is only built for a team that is not where it was.
struct Teams<'a> {
    all: &'a [Team],
    by_name: OnceCell<HashMap<&'a str, &'a Team>>,
}
impl<'a> Teams<'a> {
    fn new(board: &'a Scoreboard) -> Self {
        Self {
            all: &board.teams,
            by_name: OnceCell::new(),
        }
    }
    fn get(&self, name: &str) -> Option<&'a Team> {
        let by_name = self
            .by_name
            .get_or_init(|| self.all.iter().map(|t| (t.name.as_str(), t)).collect());
        by_name.get(name).copied()
    }
    /// The team named `name`, looked for at `place` first.
    fn near(&self, place: usize, name: &str) -> Option<&'a Team> {
        let there = self.all.get(place).filter(|t| t.name == name);
        there.or_else(|| self.get(name))
    }
}

/// What `now` changed since `base`, in an order [`apply`] can follow: objectives before the scores and slots that
/// name them, teams before their members.
pub fn diff(base: &Scoreboard, now: &Scoreboard) -> Vec<BoardOp> {
    let mut ops = Vec::new();
    if base == now {
        return ops;
    }
    for o in &base.objectives {
        if now.objective(&o.name).is_none() {
            ops.push(BoardOp::ObjectiveRemoved(o.name.clone()));
        }
    }
    for o in &now.objectives {
        if base.objective(&o.name) != Some(o) {
            ops.push(BoardOp::Objective(o.clone()));
        }
    }
    let slots: BTreeSet<&String> = base.display.keys().chain(now.display.keys()).collect();
    for slot in slots {
        let (was, is) = (base.display.get(slot), now.display.get(slot));
        if was != is {
            ops.push(BoardOp::Display {
                slot: slot.clone(),
                objective: is.cloned(),
            });
        }
    }
    for (holder, scores) in &now.scores {
        let before = base.scores.get(holder);
        for (objective, s) in scores {
            let b = before.and_then(|m| m.get(objective));
            if b == Some(s) {
                continue;
            }
            let created = b.is_none();
            let (value, locked, display, format) = match b {
                Some(b) => (
                    b.value,
                    Some(b.locked),
                    Some(&b.display),
                    Some(&b.number_format),
                ),
                None => (0, None, None, None),
            };
            ops.push(BoardOp::Score {
                holder: holder.clone(),
                objective: objective.clone(),
                created,
                delta: s.value.wrapping_sub(value),
                locked: (locked != Some(s.locked)).then_some(s.locked),
                display: (display != Some(&s.display)).then(|| s.display.clone()),
                number_format: (format != Some(&s.number_format)).then(|| s.number_format.clone()),
            });
        }
    }
    for (holder, scores) in &base.scores {
        let after = now.scores.get(holder);
        for objective in scores.keys() {
            // An objective removed takes its scores with it: its removal says so.
            if after.is_none_or(|m| !m.contains_key(objective))
                && now.objective(objective).is_some()
            {
                ops.push(BoardOp::ScoreReset {
                    holder: holder.clone(),
                    objective: objective.clone(),
                });
            }
        }
    }
    let (base_teams, now_teams) = (Teams::new(base), Teams::new(now));
    for (i, t) in base.teams.iter().enumerate() {
        if now_teams.near(i, &t.name).is_none() {
            ops.push(BoardOp::TeamRemoved(t.name.clone()));
        }
    }
    for (i, t) in now.teams.iter().enumerate() {
        if base_teams
            .near(i, &t.name)
            .is_none_or(|b| !same_settings(b, t))
        {
            let mut settings = t.clone();
            settings.players = Default::default();
            ops.push(BoardOp::Team(settings));
        }
    }
    let members: BTreeSet<&str> = base.team_members().chain(now.team_members()).collect();
    for holder in members {
        let was = base.team_of.get(holder);
        let is = now.team_of.get(holder);
        // A team removed takes its members with it: its removal says so.
        if was != is && (is.is_some() || was.is_some_and(|t| now_teams.get(t).is_some())) {
            ops.push(BoardOp::Member {
                holder: holder.to_owned(),
                team: is.cloned(),
            });
        }
    }
    ops
}

/// Takes in one change another copy of the board made. A change to something this board no longer has (a score
/// of an objective removed here meanwhile, a member of a team removed) is dropped: the removal won.
pub fn apply(board: &mut Scoreboard, op: &BoardOp) {
    match op {
        BoardOp::Objective(o) => {
            if board
                .objective(&o.name)
                .is_some_and(|e| e.criteria != o.criteria)
            {
                board.remove_objective(&o.name);
            }
            match board.objective_mut(&o.name) {
                Some(e) => *e = o.clone(),
                None => {
                    board.add_objective(
                        &o.name,
                        &o.criteria,
                        o.display_name.clone(),
                        o.render_type,
                        o.display_auto_update,
                        o.number_format.clone(),
                    );
                }
            }
        }
        BoardOp::ObjectiveRemoved(name) => board.remove_objective(name),
        BoardOp::Display { slot, objective } => match objective {
            Some(o) if board.objective(o).is_none() => {}
            _ => board.set_display_objective(slot, objective.as_deref()),
        },
        BoardOp::Score {
            holder,
            objective,
            created,
            delta,
            locked,
            display,
            number_format,
        } => {
            if board.objective(objective).is_none() {
                return;
            }
            let s = board.score_mut(holder, objective);
            s.value = s.value.wrapping_add(*delta);
            let _ = created;
            if let Some(l) = locked {
                s.locked = *l;
            }
            if let Some(d) = display {
                s.display.clone_from(d);
            }
            if let Some(f) = number_format {
                s.number_format.clone_from(f);
            }
        }
        BoardOp::ScoreReset { holder, objective } => board.reset_one(holder, objective),
        BoardOp::Team(t) => {
            let team = board.add_team(&t.name);
            let players = std::mem::take(&mut team.players);
            *team = t.clone();
            team.players = players;
        }
        BoardOp::TeamRemoved(name) => board.remove_team(name),
        BoardOp::Member { holder, team } => match team {
            Some(t) if board.team(t).is_some() => {
                if board.team_of.get(holder) != Some(t) {
                    board.add_to_team(holder, t);
                }
            }
            Some(_) => {}
            None => {
                board.remove_from_team(holder);
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scoreboard::{RenderType, literal};

    fn board() -> Scoreboard {
        let mut b = Scoreboard::default();
        b.add_objective(
            "points",
            "dummy",
            literal("Points"),
            RenderType::Integer,
            false,
            None,
        );
        b.set("Alice", "points", 10);
        b
    }

    /// What two regions changed from one snapshot, applied in turn to the board the snapshot was of.
    fn merged(
        global: &Scoreboard,
        a: impl FnOnce(&mut Scoreboard),
        b: impl FnOnce(&mut Scoreboard),
    ) -> Scoreboard {
        let (mut ra, mut rb) = (global.clone(), global.clone());
        a(&mut ra);
        b(&mut rb);
        let mut out = global.clone();
        for op in diff(global, &ra).iter().chain(&diff(global, &rb)) {
            apply(&mut out, op);
        }
        out
    }

    #[test]
    fn two_regions_that_change_one_score_in_the_same_tick_lose_neither_change() {
        let global = board();
        let out = merged(
            &global,
            |r| {
                r.add("Alice", "points", 3);
            },
            |r| {
                r.add("Alice", "points", -1);
                r.add("Bob", "points", 5);
            },
        );
        assert_eq!(out.score("Alice", "points").unwrap().value, 12);
        assert_eq!(out.score("Bob", "points").unwrap().value, 5);
        // A score both regions made from nothing: both counts.
        let out = merged(
            &global,
            |r| {
                r.add("Carol", "points", 1);
            },
            |r| {
                r.add("Carol", "points", 1);
            },
        );
        assert_eq!(out.score("Carol", "points").unwrap().value, 2);
        // One region locks it, the other moves it: both stand.
        let out = merged(
            &global,
            |r| r.score_mut("Alice", "points").locked = false,
            |r| {
                r.add("Alice", "points", 4);
            },
        );
        let s = out.score("Alice", "points").unwrap();
        assert_eq!((s.value, s.locked), (14, false));
    }

    #[test]
    fn only_the_teams_that_changed_among_many_are_told() {
        let mut base = Scoreboard::default();
        for i in 0..50 {
            base.add_team(&format!("t{i}"));
            base.add_to_team(&format!("p{i}"), &format!("t{i}"));
        }
        let mut now = base.clone();
        assert_eq!(diff(&base, &now), []);
        now.team_mut("t7").unwrap().prefix = literal("[7] ");
        now.remove_team("t20");
        now.add_team("new");
        now.add_to_team("p30", "t31");
        now.remove_from_team("p40");

        let mut told: Vec<String> = diff(&base, &now)
            .iter()
            .map(|op| match op {
                BoardOp::Team(t) => format!("team {}", t.name),
                BoardOp::TeamRemoved(name) => format!("removed {name}"),
                BoardOp::Member { holder, team } => format!("{holder} in {team:?}"),
                other => panic!("{other:?}"),
            })
            .collect();
        told.sort();
        assert_eq!(
            told,
            [
                "p30 in Some(\"t31\")",
                "p40 in None",
                "removed t20",
                "team new",
                "team t7"
            ]
        );
    }

    #[test]
    fn objectives_slots_teams_and_members_made_or_removed_in_a_region_reach_the_global_board() {
        let mut global = board();
        global.add_team("red");
        global.add_to_team("Alice", "red");
        let mut region = global.clone();
        region.add_objective(
            "kills",
            "playerKillCount",
            literal("Kills"),
            RenderType::Hearts,
            true,
            None,
        );
        region.set("Alice", "kills", 2);
        region.set_display_objective("sidebar", Some("kills"));
        region.reset_one("Alice", "points");
        let blue = region.add_team("blue");
        blue.prefix = literal("[B] ");
        blue.color = Some("blue".into());
        region.add_to_team("Alice", "blue");
        region.add_to_team("Bob", "blue");
        region.remove_team("red");
        let mut out = global.clone();
        for op in diff(&global, &region) {
            apply(&mut out, &op);
        }
        assert_eq!(out.objective("kills"), region.objective("kills"));
        assert_eq!(out.score("Alice", "kills").unwrap().value, 2);
        assert!(out.score("Alice", "points").is_none());
        assert_eq!(
            out.display_objective("sidebar").map(|o| o.name.as_str()),
            Some("kills")
        );
        assert!(out.team("red").is_none());
        assert_eq!(out.team("blue"), region.team("blue"));
        assert_eq!(
            out.players_team("Bob").map(|t| t.name.as_str()),
            Some("blue")
        );
        // Taking in the same board's changes again finds nothing more.
        assert!(diff(&out, &region).is_empty());
        // A removal on the global board wins over a region's change to what it removed.
        let mut global = board();
        let mut late = global.clone();
        late.add("Alice", "points", 1);
        global.remove_objective("points");
        for op in diff(&board(), &late) {
            apply(&mut global, &op);
        }
        assert!(global.objective("points").is_none() && global.score("Alice", "points").is_none());
    }
}
