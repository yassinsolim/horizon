//! Loot functions and nested tables a data pack can write that vanilla's own tables do not.
use super::*;

/// Rolls the loot table `json`, loaded as `minecraft:test`, beside one enchantment.
fn roll(name: &str, json: &str, params: &EntityLootParams) -> Vec<LootStack> {
    let root = std::env::temp_dir().join(format!("loot-modifier-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let files = [
        (
            "items.json",
            r#"{"minecraft:book":{"minecraft:enchantable":{"value":1}}}"#,
        ),
        ("data/minecraft/loot_table/test.json", json),
        (
            "data/minecraft/enchantment/sharpness.json",
            r#"{"supported_items":"minecraft:diamond_sword","weight":10,"max_level":1,
                "min_cost":{"base":1,"per_level_above_first":0},
                "max_cost":{"base":100,"per_level_above_first":0},
                "anvil_cost":1,"slots":["mainhand"]}"#,
        ),
    ];
    for (path, text) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let defaults = crate::item_defaults::read(&root).unwrap();
    let data = LootData::load(&root, &PackOverlay::NONE, &defaults).unwrap();
    let _ = fs::remove_dir_all(&root);
    data.roll_entity("minecraft:test", &mut LegacyRandom::new(1), params)
}

/// One item with `modifier` run over it.
fn modified(name: &str, item: &str, modifier: &str) -> Vec<LootStack> {
    let table = format!(
        r#"{{"pools":[{{"rolls":1,"entries":[{{"type":"minecraft:item","name":"{item}","modifier":{modifier}}}]}}]}}"#
    );
    roll(name, &table, &EntityLootParams::default())
}

fn custom_data(stack: &LootStack) -> Option<&Tag> {
    let (_, value) = stack
        .components
        .iter()
        .find(|(id, _)| id == "minecraft:custom_data")?;
    value.as_ref()
}

/// `Mth.clamp`'s order, as the enchantment evaluator has it: the codec refuses crossed bounds,
/// this loader does not, and a pack must not stop the game.
#[test]
fn a_clamped_level_value_with_crossed_bounds_does_not_panic() {
    let value = serde_json::json!({"type":"minecraft:clamped","value":3,"min":4,"max":2});
    assert_eq!(level_value(&value, 1), 4.0);
}

/// `SetCustomDataFunction` holds the parsed `CompoundTag`: each value keeps its NBT type.
#[test]
fn set_custom_data_keeps_the_types_its_snbt_names() {
    let stacks = modified(
        "custom-data-types",
        "minecraft:stick",
        r#"[{"type":"minecraft:set_custom_data","tag":"{keep:1,n:{a:5L}}"},
            {"type":"minecraft:set_custom_data","tag":"{ids:[I;1,2],n:{b:2s}}"}]"#,
    );
    let want = Tag::compound([
        ("keep", Tag::Int(1)),
        (
            "n",
            Tag::compound([("a", Tag::Long(5)), ("b", Tag::Short(2))]),
        ),
        ("ids", Tag::IntArray(vec![1, 2])),
    ]);
    assert_eq!(custom_data(&stacks[0]), Some(&want));
}

/// `NbtProviders.CODEC` reads a context provider written as its bare target.
#[test]
fn copy_custom_data_reads_a_source_written_as_its_target() {
    let mut this = LootEntity::new("minecraft:zombie");
    this.nbt = Some(Tag::compound([("x", Tag::Int(7))]));
    let params = EntityLootParams {
        this,
        ..Default::default()
    };
    let stacks = roll(
        "copy-source",
        r#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:stick",
            "modifier":{"type":"minecraft:copy_custom_data","source":"this",
                "ops":[{"source":"x","target":"y","op":"replace"}]}}]}]}"#,
        &params,
    );
    let want = Tag::compound([("y", Tag::Int(7))]);
    assert_eq!(custom_data(&stacks[0]), Some(&want));
}

/// `LootContext.VisitedEntry` holds the table itself, so only a table inside itself is a loop.
#[test]
fn an_inline_table_inside_another_still_rolls() {
    let nested = r#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:loot_table","value":
        {"pools":[{"rolls":1,"entries":[{"type":"minecraft:loot_table","value":
            {"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:diamond"}]}]}
        }]}]}}]}]}"#;
    let stacks = roll("inline", nested, &EntityLootParams::default());
    assert_eq!(stacks.len(), 1);
    assert_eq!(stacks[0].item, "minecraft:diamond");
    // A named table that reaches itself through an inline one is still cut off.
    let looped = r#"{"pools":[
        {"rolls":1,"entries":[{"type":"minecraft:loot_table","value":
            {"pools":[{"rolls":1,"entries":[{"type":"minecraft:loot_table","value":"minecraft:test"}]}]}}]},
        {"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:diamond"}]}]}"#;
    let stacks = roll("looped", looped, &EntityLootParams::default());
    assert_eq!(stacks.len(), 1);
}

/// `IntLimit`'s bounds are number providers.
#[test]
fn limit_count_evaluates_its_bounds() {
    for (limit, want) in [
        (r#"{"max":{"type":"minecraft:uniform","min":5,"max":5}}"#, 5),
        (r#"{"min":{"type":"minecraft:constant","value":50}}"#, 50),
        (r#"{"min":2,"max":30}"#, 30),
    ] {
        let modifier = format!(
            r#"[{{"type":"minecraft:set_count","count":40}},{{"type":"minecraft:limit_count","limit":{limit}}}]"#
        );
        let stacks = modified("limit", "minecraft:stick", &modifier);
        let count: i32 = stacks.iter().map(|stack| stack.count).sum();
        assert_eq!(count, want, "{limit}");
    }
}

/// `EnchantmentHelper.enchantItem` and `EnchantRandomlyFunction` make a new enchanted book of
/// any stack of books: one of them, without the components the books had.
#[test]
fn enchanting_a_stack_of_books_makes_one_enchanted_book() {
    for enchant in [
        r#"{"type":"minecraft:enchant_randomly"}"#,
        r#"{"type":"minecraft:enchant_with_levels","levels":10}"#,
    ] {
        let modifier = format!(
            r#"[{{"type":"minecraft:set_count","count":3}},
                {{"type":"minecraft:set_custom_data","tag":"{{a:1}}"}},{enchant}]"#
        );
        let stacks = modified("books", "minecraft:book", &modifier);
        assert_eq!(stacks.len(), 1, "{enchant}");
        assert_eq!(stacks[0].item, "minecraft:enchanted_book");
        assert_eq!(stacks[0].count, 1);
        assert_eq!(custom_data(&stacks[0]), None);
        assert!(!stacks[0].enchantments.is_empty());
    }
}

/// `SetOminousBottleAmplifierFunction` clamps to the component's 0 to 4.
#[test]
fn an_ominous_bottle_amplifier_stays_in_range() {
    for (amplifier, want) in [(300, 4), (3, 3), (-1, 0)] {
        let modifier = format!(
            r#"{{"type":"minecraft:set_ominous_bottle_amplifier","amplifier":{amplifier}}}"#
        );
        let stacks = modified("ominous", "minecraft:ominous_bottle", &modifier);
        assert_eq!(stacks[0].ominous_amplifier, Some(want), "{amplifier}");
    }
}
