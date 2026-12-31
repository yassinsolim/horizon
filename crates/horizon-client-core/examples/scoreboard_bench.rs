//! Times what a scoreboard with many teams or score holders costs: the changes a region tick sends
//! (`scoreboard::sync::diff`), saving and loading. Prints one time and one hash of the results per
//! workload, so two builds can be compared.
//!
//! `cargo run --release -p horizon-client-core --example scoreboard_bench`
use horizon_client_core::scoreboard::{RenderType, Scoreboard, literal, sync::diff};
use std::{
    fmt::Debug,
    hash::{DefaultHasher, Hash, Hasher},
    hint::black_box,
    time::Instant,
};

fn board(teams: usize, objectives: usize, holders: usize) -> Scoreboard {
    let mut b = Scoreboard::default();
    for i in 0..objectives {
        b.add_objective(
            &format!("objective_{i}"),
            "dummy",
            literal("Points"),
            RenderType::Integer,
            false,
            None,
        );
    }
    for i in 0..teams {
        b.add_team(&format!("team_{i}"));
    }
    for i in 0..holders {
        let holder = format!("holder_{i}");
        b.set(&holder, &format!("objective_{}", i % objectives), i as i32);
        if teams > 0 {
            b.add_to_team(&holder, &format!("team_{}", i % teams));
        }
    }
    b
}

fn time<T: Debug>(name: &str, rounds: u32, mut run: impl FnMut() -> T) {
    let mut hash = DefaultHasher::new();
    format!("{:?}", run()).hash(&mut hash);
    let start = Instant::now();
    for _ in 0..rounds {
        black_box(run());
    }
    let each = start.elapsed().as_secs_f64() * 1e6 / f64::from(rounds);
    println!("{name} {each:.2} us {:016x}", hash.finish());
}

fn main() {
    for (teams, rounds) in [(4, 20_000), (50, 4_000), (1000, 60)] {
        let base = board(teams, 2, teams);
        let mut now = base.clone();
        now.set("holder_1", "objective_1", 99);
        time(&format!("diff_{teams}_teams"), rounds, || diff(&base, &now));
        time(&format!("pack_{teams}_teams"), rounds / 4, || base.pack());
        let saved = base.pack();
        time(&format!("unpack_{teams}_teams"), rounds / 10, || {
            Scoreboard::unpack(&saved)
        });
    }
    let sparse = board(0, 50, 5000);
    time("pack_50_objectives_5000_holders", 60, || sparse.pack());
}
