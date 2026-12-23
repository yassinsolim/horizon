//! `CallFunction.execute` has no depth limit, only the command quota stops a
//! recursion; `execute if function #tag` runs the tag in an isolated frame
//! that a `return` discards (`ExecuteCommand.addIsolatedCall`, `Frame.discard`).
use super::*;
use horizon_client::datapack::FunctionLine;

fn add_function(game: &mut Game<'_>, id: &str, lines: &[&str]) {
    game.fns.store.functions.insert(
        id.into(),
        Function {
            id: id.into(),
            lines: lines
                .iter()
                .map(|l| FunctionLine::Command((*l).into()))
                .collect(),
            parameters: Vec::new(),
        },
    );
}

fn run(game: &mut Game<'_>, line: &str) {
    game.exec = ExecState::default();
    let source = game.player_source();
    let _ = game.execute_line(line, source);
}

fn score(game: &Game<'_>, holder: &str) -> Option<i32> {
    game.score.board.score(holder, "t").map(|s| s.value)
}

fn game<'a>(resources: &'a mut Option<std::sync::Arc<crate::game::Resources>>) -> Game<'a> {
    let mut game = crate::game::native_machines::tests::server_game(resources);
    game.build_registries();
    game.set_allow_commands(true);
    game.fns.loaded = true;
    run(&mut game, "scoreboard objectives add t dummy");
    game
}

#[test]
#[ignore = "daily"]
fn a_deep_recursion_runs_to_its_end_and_a_runaway_one_ends_at_the_quota_or_the_native_bound() {
    // The call nests on the native stack, which the thread that runs commands
    // reserves guest-sized; libtest's own thread is far too small for it.
    horizon_guest_stack::run_on_guest_stack(deep_recursion);
}

fn deep_recursion() {
    let mut resources = None;
    let mut game = game(&mut resources);
    add_function(
        &mut game,
        "t:countdown",
        &[
            "scoreboard players remove #n t 1",
            "execute if score #n t matches 1.. run function t:countdown",
        ],
    );
    run(&mut game, "scoreboard players set #n t 300");
    run(&mut game, "function t:countdown");
    assert_eq!(score(&game, "#n"), Some(0));

    // An unconditional recursion: on a test thread's stack it would overflow
    // long before the quota without the guest-sized stack.
    add_function(
        &mut game,
        "t:runaway",
        &["scoreboard players add #r t 1", "function t:runaway"],
    );
    // A quota below the native bound still stops the recursion.
    run(&mut game, "gamerule max_command_sequence_length 4000");
    run(&mut game, "function t:runaway");
    assert_eq!(score(&game, "#r"), Some(2000));

    // A quota above it stops at the native bound instead: 128 MiB of guest
    // stack at the 16 KiB per-level budget. Without that bound this reaches
    // 10000 (safe here), and the default 65536 would overflow the stack.
    run(&mut game, "scoreboard players set #r t 0");
    run(&mut game, "gamerule max_command_sequence_length 20000");
    run(&mut game, "function t:runaway");
    assert_eq!(score(&game, "#r"), Some(8192));
}

#[test]
#[ignore = "daily"]
fn a_function_tag_condition_stops_at_its_first_return() {
    let mut resources = None;
    let mut game = game(&mut resources);
    add_function(&mut game, "t:first", &["return 1"]);
    add_function(&mut game, "t:second", &["scoreboard players add #c t 1"]);
    add_function(
        &mut game,
        "t:failing",
        &["scoreboard players add #failing t 1", "return fail"],
    );
    add_function(&mut game, "t:third", &["scoreboard players add #third t 1"]);
    let tag = |ids: &[&str]| {
        ids.iter()
            .map(|id| ((*id).to_owned(), true, false))
            .collect()
    };
    let tags = &mut game.fns.store.function_tags;
    tags.insert("t:p".into(), tag(&["t:first", "t:second"]));
    tags.insert("t:r".into(), tag(&["t:failing", "t:third"]));

    run(
        &mut game,
        "execute if function #t:p run scoreboard players set #ok t 1",
    );
    assert_eq!((score(&game, "#c"), score(&game, "#ok")), (None, Some(1)));

    // `return fail` discards the frame too, and its 0 is what `unless` tests.
    run(
        &mut game,
        "execute unless function #t:r run scoreboard players set #kept t 1",
    );
    assert_eq!(
        [
            score(&game, "#failing"),
            score(&game, "#third"),
            score(&game, "#kept")
        ],
        [Some(1), None, Some(1)]
    );
}

/// `FunctionArgument.getFunctionOrTag` throws for an unknown function or tag before
/// `ScheduleCommand.schedule` looks at the time; a tag without functions is still scheduled.
#[test]
#[ignore = "daily"]
fn only_a_known_function_or_tag_is_scheduled() {
    let mut resources = None;
    let mut game = game(&mut resources);
    let source = game.player_source();
    let error = |game: &mut Game<'_>, line: &str| {
        game.exec = ExecState::default();
        game.execute_line(line, source).err().map(|e| e.message)
    };
    assert_eq!(
        error(&mut game, "schedule function #t:missing 5t"),
        Some(err("arguments.function.tag.unknown", &[&"t:missing"]).message)
    );
    assert_eq!(
        error(&mut game, "schedule function t:missing 0t"),
        Some(err("arguments.function.unknown", &[&"t:missing"]).message)
    );
    assert_eq!(game.fns.schedule.iter().count(), 0);

    game.fns
        .store
        .function_tags
        .insert("t:empty".into(), Vec::new());
    assert_eq!(error(&mut game, "schedule function #t:empty 5t"), None);
    assert_eq!(game.fns.schedule.iter().count(), 1);
}

/// `return run` returns what its command reports: `BuildContexts.execute` runs it for the first source only and
/// fails the frame without one, and `FunctionCommand.queueFunctionsAsReturn` for functions that do not return.
#[test]
#[ignore = "daily"]
fn return_run_returns_what_its_one_command_reports() {
    let mut resources = None;
    let mut game = game(&mut resources);
    add_function(&mut game, "t:fail", &["return fail"]);
    add_function(&mut game, "t:none", &["scoreboard players add #none t 1"]);
    add_function(&mut game, "t:three", &["return 3"]);
    add_function(
        &mut game,
        "t:four",
        &["scoreboard players add #four t 1", "return 4"],
    );
    for (id, functions) in [
        ("t:both", ["t:three", "t:four"]),
        ("t:failing", ["t:fail", "t:none"]),
    ] {
        let functions = functions.map(|id| (id.to_owned(), true, false));
        game.fns
            .store
            .function_tags
            .insert(id.into(), functions.into());
    }
    let mut returns = |command: &str| {
        add_function(&mut game, "t:f", &[&format!("return run {command}")]);
        run(
            &mut game,
            "execute store success score #s t run function t:f",
        );
        let success = score(&game, "#s");
        run(
            &mut game,
            "execute store result score #r t run function t:f",
        );
        (success.unwrap(), score(&game, "#r").unwrap())
    };
    assert_eq!(returns("function t:fail"), (0, 0));
    assert_eq!(returns("function t:none"), (0, 0));
    assert_eq!(
        returns("execute if entity @e[tag=nobody] run function t:three"),
        (0, 0)
    );
    assert_eq!(returns("execute if score #x t matches 1"), (0, 0));
    assert_eq!(returns("function #t:both"), (1, 3));
    assert_eq!(returns("return 5"), (1, 5));
    assert_eq!(returns("scoreboard players set #x t 0"), (1, 0));
    assert_eq!(score(&game, "#four"), None);

    // Without `return run`, the functions of a tag succeed with their sum once one returned at all.
    run(
        &mut game,
        "execute store success score #s t run function #t:failing",
    );
    assert_eq!(score(&game, "#s"), Some(1));
}
