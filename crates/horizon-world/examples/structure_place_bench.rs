//! Structure template placement: every template of the village, bastion, trail
//! ruins, trial chamber, ancient city and outpost pools with its own processor
//! list, then every ruined portal with `block_age`.
//!
//! structure_place_bench <client resource dir> [--rounds R]
//!
//! Prints the median time of a round of each set, and a Sha256 over every block
//! and block entity the placements write, to compare two builds.
use horizon_core::{nbt::Tag, random::LegacyRandom};
use horizon_world::{
    DATA_VERSION,
    fluid::{FluidState, FluidStateTable},
    heightmap::HeightmapType,
    registry::{BlockRegistry, BlockStateId},
    worldgen::{
        anchor::WorldGenerationContext,
        block_feature::FeatureBlockBindings,
        feature::FeatureWorld,
        placement::{PlacementContext, PlacementQueryError},
        structure::{
            Rotation, StateTransforms, StructureResources,
            processor::{PlaceSettings, Processor, ProcessorList, place_in_world},
            template::StructureTemplate,
        },
        tags::TagDefinitions,
    },
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    sync::{Arc, OnceLock},
    time::Instant,
};

type Error = Box<dyn std::error::Error>;

/// Side of the wrapping cube of blocks the templates are placed in.
const SIDE: usize = 128;

fn tag(v: &Value) -> Tag {
    match v {
        Value::String(s) => Tag::String(s.as_str().into()),
        Value::Number(n) => Tag::Int(n.as_i64().unwrap() as i32),
        Value::Array(a) => Tag::List(a.iter().map(tag).collect()),
        Value::Object(o) => {
            Tag::Compound(o.iter().map(|(k, v)| (k.as_str().into(), tag(v))).collect())
        }
        _ => panic!("invalid registry metadata"),
    }
}

fn registry(resources: &Path) -> Result<&'static BlockRegistry, Error> {
    static REGISTRY: OnceLock<BlockRegistry> = OnceLock::new();
    let facts: Value = serde_json::from_str(&fs::read_to_string(resources.join("facts.json"))?)?;
    let states = facts["states"].as_array().unwrap();
    let registry = BlockRegistry::from_nbt(&Tag::compound([
        ("DataVersion", Tag::Int(DATA_VERSION)),
        (
            "states",
            Tag::List(states.iter().map(|v| tag(&v[4])).collect()),
        ),
        ("defaults", tag(&facts["defaults"])),
    ]))?;
    Ok(REGISTRY.get_or_init(|| registry))
}

struct World {
    blocks: Vec<BlockStateId>,
    fluids: FluidStateTable,
    /// Set for the untimed round that hashes what is written.
    written: Option<Sha256>,
}
impl World {
    fn index(p: [i32; 3]) -> usize {
        let [x, y, z] = p.map(|c| c as usize % SIDE);
        (y * SIDE + z) * SIDE + x
    }
}
impl FeatureWorld for World {
    type Error = PlacementQueryError;
    fn block(&mut self, p: [i32; 3]) -> Result<BlockStateId, Self::Error> {
        Ok(self.blocks[Self::index(p)])
    }
    fn set_block(
        &mut self,
        p: [i32; 3],
        state: BlockStateId,
        flags: i32,
    ) -> Result<bool, Self::Error> {
        self.blocks[Self::index(p)] = state;
        if let Some(hash) = &mut self.written {
            for n in [p[0], p[1], p[2], state.0 as i32, flags] {
                hash.update(n.to_le_bytes());
            }
        }
        Ok(true)
    }
}
impl PlacementContext for World {
    fn world_seed(&mut self) -> Result<i64, PlacementQueryError> {
        Ok(42)
    }
    fn block_state(&mut self, p: [i32; 3]) -> Result<BlockStateId, PlacementQueryError> {
        self.block(p)
    }
    fn fluid_state(&mut self, p: [i32; 3]) -> Result<FluidState, PlacementQueryError> {
        Ok(self.fluids.get(self.blocks[Self::index(p)]).unwrap())
    }
    fn set_block_entity(
        &mut self,
        p: [i32; 3],
        nbt: horizon_core::nbt::Compound,
    ) -> Result<(), PlacementQueryError> {
        if let Some(hash) = &mut self.written {
            hash.update(format!("{p:?}{nbt:?}"));
        }
        Ok(())
    }
    fn generation(&self) -> WorldGenerationContext {
        WorldGenerationContext::new(-64, 384, 63)
    }
    fn min_y(&mut self) -> Result<i32, PlacementQueryError> {
        Ok(-64)
    }
    fn height(&mut self, _: HeightmapType, _: i32, _: i32) -> Result<i32, PlacementQueryError> {
        Ok(64)
    }
}

type Piece = (Arc<StructureTemplate>, ProcessorList);

/// The single-template elements of a pool, however deep in its lists.
fn elements<'v>(value: &'v Value, out: &mut Vec<(&'v str, &'v Value)>) {
    match value {
        Value::Object(o) => {
            if let (Some(Value::String(at)), Some(list)) = (o.get("location"), o.get("processors"))
            {
                out.push((at, list));
            }
            o.values().for_each(|v| elements(v, out));
        }
        Value::Array(a) => a.iter().for_each(|v| elements(v, out)),
        _ => {}
    }
}

fn place(
    world: &mut World,
    resources: &StructureResources,
    pieces: &[Piece],
) -> Result<u64, Error> {
    let mut blocks = 0;
    for (i, (template, list)) in pieces.iter().enumerate() {
        let mut random = LegacyRandom::new(i as i64);
        let mut settings = PlaceSettings::new(Rotation::from_name("none").unwrap());
        settings.processors.push(&Processor::JigsawReplacement);
        settings.processors.extend(list.0.iter());
        settings.known_shape = true;
        settings.ignore_entities = true;
        let at = [16, 64, 16];
        place_in_world(
            world,
            resources,
            template,
            at,
            at,
            &mut settings,
            Some(&mut random),
            18,
        )?;
        blocks += template.palettes()[0].blocks().len() as u64;
    }
    Ok(blocks)
}

fn main() -> Result<(), Error> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = Path::new(args.first().ok_or("no resource dir")?);
    let rounds: usize = match args.iter().position(|a| a == "--rounds") {
        Some(i) => args.get(i + 1).ok_or("--rounds needs a number")?.parse()?,
        None => 21,
    };
    let registry = registry(dir)?;
    let bundle = |name: &str| fs::read_to_string(dir.join(format!("worldgen/{name}.json")));
    let mut definitions = TagDefinitions::default();
    let files: BTreeMap<String, String> = serde_json::from_str(&bundle("block_tags")?)?;
    for (tag, json) in &files {
        definitions.apply_json(tag, "vanilla", json)?;
    }
    let tags = definitions
        .build_resources(|id| registry.default_state(id).is_some().then(|| id.to_owned()));
    let transforms = StateTransforms::from_json(
        &fs::read_to_string(dir.join("worldgen/blocks/structure-blocks.json"))?,
        registry.len(),
    )?;
    let resources = StructureResources::new(
        registry,
        transforms,
        &dir.join("worldgen/structure"),
        serde_json::from_str(&bundle("processor_lists")?)?,
        &tags,
    );
    let bindings = FeatureBlockBindings::with_tags(registry, BTreeSet::new(), &tags)?;

    let pools: BTreeMap<String, String> = serde_json::from_str(&bundle("template_pools")?)?;
    let mut jigsaw: Vec<Piece> = Vec::new();
    for pool in pools.values() {
        let pool: Value = serde_json::from_str(pool)?;
        let mut found = Vec::new();
        elements(&pool, &mut found);
        for (at, list) in found {
            let template = resources.template(at).ok_or("no template")?;
            if !template.palettes().is_empty() {
                let list = ProcessorList::decode(&list.to_string(), &resources, &bindings)?;
                jigsaw.push((template, list));
            }
        }
    }
    let age = json!([{"processor_type": "minecraft:block_age", "mossiness": 0.2}]).to_string();
    let mut portals: Vec<Piece> = Vec::new();
    for name in (1..=10)
        .map(|i| format!("portal_{i}"))
        .chain((1..=3).map(|i| format!("giant_portal_{i}")))
    {
        let template = resources
            .template(&format!("minecraft:ruined_portal/{name}"))
            .ok_or("no template")?;
        let list = ProcessorList::decode(&age, &resources, &bindings)?;
        portals.push((template, list));
    }

    let stone = registry.default_state("minecraft:stone").unwrap();
    for (name, pieces) in [("jigsaw", &jigsaw), ("ruined_portal", &portals)] {
        let mut world = World {
            blocks: vec![stone; SIDE * SIDE * SIDE],
            fluids: FluidStateTable::new(registry)?,
            written: Some(Sha256::new()),
        };
        let blocks = place(&mut world, &resources, pieces)?;
        let hash = world.written.take().unwrap().finalize();
        let hash: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        let mut times: Vec<f64> = Vec::new();
        for _ in 0..rounds {
            let start = Instant::now();
            place(&mut world, &resources, pieces)?;
            times.push(start.elapsed().as_secs_f64() * 1e3);
        }
        times.sort_by(f64::total_cmp);
        println!(
            "{name}: {} pieces, {blocks} blocks, median {:.3} ms, min {:.3} ms, sha256 {hash}",
            pieces.len(),
            times[times.len() / 2],
            times[0],
        );
    }
    Ok(())
}
