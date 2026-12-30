use crate::fault::{Checked, Fault, OrFault};

use mcrs_minecraft_worldgen_feature::template::FrozenPalette;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Cursor;
use std::sync::{Arc, LazyLock};

use bytes::Buf;
use glam::IVec3;
use mcrs_minecraft_block_entity::{TypedBlockEntity, is_loot_container};
use mcrs_minecraft_block_predicate::block_state::BlockState;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_codec::Holder;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_core::{Mirror, Rotation};
use mcrs_minecraft_fixtures::fixture;
use mcrs_minecraft_nbt::Nbt;
use mcrs_minecraft_nbt::nbt_read_helper::NbtReadHelper;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::to_nbt_compound;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::block_pos_seed;
use mcrs_minecraft_random::fnv1a;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_resource::{ResourceLocationBuf, TagKeyBuf, rl};
use mcrs_minecraft_structure_piece::piece::LiquidSettings;
use mcrs_minecraft_volume::{BoxVolume, Volume, VoxelStore};
use mcrs_minecraft_worldgen_feature::compile::CompiledPlacedFeature;
use mcrs_minecraft_worldgen_feature::placer::{BoxRegion, WorldStates};
use mcrs_minecraft_worldgen_feature::proto::{
    Feature, PlacedFeature, ProcessorRule, StructureProcessor, processor_list,
};
use mcrs_minecraft_worldgen_feature::rule_test::RuleTest;
use mcrs_minecraft_worldgen_fixtures::dump_string;
use mcrs_minecraft_worldgen_template_place::{
    ChainKind, EntitySpawning, Placement, SettingsRandom, compile_chain, place_template,
};
use mcrs_voxel::{BlockPos, BoundingBox};

use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_registry_fixtures::biome_registry;
use mcrs_minecraft_registry_fixtures::blocks;
use mcrs_minecraft_registry_fixtures::corpus;
use mcrs_minecraft_registry_fixtures::corpus_state_of;
use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, FeatureBuffers, Site};
use mcrs_minecraft_worldgen_generator::feature_program::FeatureProgram;
use mcrs_minecraft_worldgen_generator::structure_place::place_element;
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::build_program_with;
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::corpus_features;
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::one_step;
use mcrs_minecraft_worldgen_generator_fixtures::structures::freeze;
use mcrs_minecraft_worldgen_generator_fixtures::structures::frozen_shared;
use mcrs_minecraft_worldgen_generator_fixtures::structures::parse_state;
use mcrs_minecraft_worldgen_generator_fixtures::structures::resolve;
use mcrs_minecraft_worldgen_structure::frozen::{ElementId, FrozenElement};

const MAGIC: &[u8; 8] = b"MCTMPLP2";
const BIOME: &str = "minecraft:plains";
const WORLD_SEED: i64 = 0x5EED;

struct DumpEntity {
    pos: [i32; 3],
    type_id: String,
    nbt: NbtCompound,
}

struct DumpPlacement {
    floor: u8,
    seed: i64,
    template_drawn: String,
    rotation_drawn: u8,
    pos: [i32; 3],
    placed: bool,
    count: u32,
    hash: u64,
    full: Option<Vec<([i32; 3], u32)>>,
    entities: Vec<DumpEntity>,
    rng: [i64; 2],
}

type CaseKey = (String, String, u8, u8);

pub(crate) struct DumpCase {
    pub(crate) kind: u8,
    key: CaseKey,
    rotation: u8,
    liquid: u8,
    mirror: u8,
    pivot: [i32; 3],
    position: [i32; 3],
    reference: [i32; 3],
    clip: Option<BoundingBox>,
    placements: Vec<DumpPlacement>,
}

pub(crate) struct Dump {
    types: Vec<String>,
    pub(crate) blocks: Vec<(String, String, bool)>,
    rotation_palette: Vec<String>,
    rotations: Vec<[u32; 6]>,
    palette: Vec<String>,
    pub(crate) cases: Vec<DumpCase>,
}

fn read_vec3(r: &mut bytes::Bytes) -> [i32; 3] {
    [r.get_i32_le(), r.get_i32_le(), r.get_i32_le()]
}

fn read_placement(r: &mut bytes::Bytes) -> Checked<DumpPlacement> {
    let floor = r.get_u8();
    let seed = r.get_i64_le();
    let template_drawn = dump_string(r);
    let rotation_drawn = r.get_u8();
    let pos = read_vec3(r);
    let placed = r.get_u8() == 1;
    let count = r.get_u32_le();
    let hash = r.get_u64_le();
    let full = (r.get_u8() == 1).then(|| {
        (0..count)
            .map(|_| {
                let pos = read_vec3(r);
                (pos, r.get_u32_le())
            })
            .collect()
    });
    let mut entities = Vec::new();
    for _ in 0..r.get_u32_le() {
        let pos = read_vec3(r);
        let type_id = dump_string(r);
        let len = r.get_u32_le() as usize;
        let bytes = r.copy_to_bytes(len);
        let nbt = Nbt::read(&mut NbtReadHelper::new(Cursor::new(&bytes[..])))
            .map_err(|error| Fault::new(format!("block entity at {pos:?}: {error}")))?
            .root_tag;
        entities.push(DumpEntity { pos, type_id, nbt });
    }
    let rng = [r.get_i64_le(), r.get_i64_le()];
    Ok(DumpPlacement {
        floor,
        seed,
        template_drawn,
        rotation_drawn,
        pos,
        placed,
        count,
        hash,
        full,
        entities,
        rng,
    })
}

fn read_dump() -> Checked<Dump> {
    let source = fixture("template_placement");
    let mut r = bytes::Bytes::from(source.dump(MAGIC));
    let types = (0..r.get_u32_le()).map(|_| dump_string(&mut r)).collect();
    let blocks = (0..r.get_u32_le())
        .map(|_| (dump_string(&mut r), dump_string(&mut r), r.get_u8() == 1))
        .collect();
    let rotation_palette = (0..r.get_u32_le()).map(|_| dump_string(&mut r)).collect();
    let rotations = (0..r.get_u32_le())
        .map(|_| std::array::from_fn(|_| r.get_u32_le()))
        .collect();
    let palette = (0..r.get_u32_le()).map(|_| dump_string(&mut r)).collect();
    let mut cases = Vec::new();
    for _ in 0..r.get_u32_le() {
        let kind = r.get_u8();
        let template_key = dump_string(&mut r);
        let processors_key = dump_string(&mut r);
        let projection = r.get_u8();
        let legacy = r.get_u8();
        let rotation = r.get_u8();
        let liquid = r.get_u8();
        let mirror = r.get_u8();
        let pivot = read_vec3(&mut r);
        let position = read_vec3(&mut r);
        let reference = read_vec3(&mut r);
        let clip = (r.get_u8() == 1).then(|| {
            let min = read_vec3(&mut r);
            let max = read_vec3(&mut r);
            BoundingBox {
                min: IVec3::from_array(min).into(),
                max: IVec3::from_array(max).into(),
            }
        });
        let mut placements = Vec::new();
        for _ in 0..r.get_u32_le() {
            placements.push(read_placement(&mut r)?);
        }
        cases.push(DumpCase {
            kind,
            key: (template_key, processors_key, projection, legacy),
            rotation,
            liquid,
            mirror,
            pivot,
            position,
            reference,
            clip,
            placements,
        });
    }
    assert!(!r.has_remaining(), "trailing bytes in {}", source.name());
    Ok(Dump {
        types,
        blocks,
        rotation_palette,
        rotations,
        palette,
        cases,
    })
}

pub(crate) fn block_entity_types() -> Checked<BTreeMap<&'static str, &'static str>> {
    Ok(dump()?
        .blocks
        .iter()
        .map(|(block, kind, _)| (block.as_str(), kind.as_str()))
        .collect())
}

pub(crate) fn dump() -> Checked<&'static Dump> {
    static DUMP: LazyLock<Checked<Dump>> = LazyLock::new(read_dump);
    DUMP.as_ref()
        .map_err(|fault| Fault::new(format!("{fault:?}")))
}

fn palette_name(index: u32) -> &'static str {
    dump()
        .ok()
        .and_then(|dump| dump.palette.get(index as usize))
        .map_or("an unknown state", String::as_str)
}

pub(crate) fn program() -> Checked<&'static FeatureProgram> {
    static PROGRAM: LazyLock<Checked<FeatureProgram>> = LazyLock::new(|| {
        Ok(build_program_with(
            &one_step(vec![], BIOME),
            corpus_features(),
            &biome_registry(&[BIOME])?,
            WORLD_SEED,
            Some(&**frozen_shared()),
        ))
    });
    PROGRAM
        .as_ref()
        .map_err(|fault| Fault::new(format!("{fault:?}")))
}

pub(crate) fn state_named(id: VoxelId) -> String {
    format!("{}#{}", block_name(id).unwrap_or("an unknown block"), id.0)
}

fn block_name(id: VoxelId) -> Option<&'static str> {
    Some(corpus().owner(corpus_state_of(id)?)?.identifier.as_str())
}

fn id_of(entity: &TypedBlockEntity) -> String {
    to_nbt_compound(entity)
        .ok()
        .and_then(|compound| compound.get_string("id").map(str::to_owned))
        .unwrap_or_else(|| "an unnamed block entity".to_owned())
}

pub(crate) fn canonical(compound: &NbtCompound) -> NbtCompound {
    let mut child_tags: Vec<(String, NbtTag)> = compound
        .child_tags
        .iter()
        .filter(|(_, value)| match value {
            NbtTag::List(items) => !items.is_empty(),
            NbtTag::Compound(inner) => !inner.child_tags.is_empty(),
            _ => true,
        })
        .map(|(key, value)| (key.clone(), canonical_tag(value)))
        .collect();
    child_tags.sort_by(|a, b| a.0.cmp(&b.0));
    NbtCompound { child_tags }
}

pub(crate) fn canonical_tag(tag: &NbtTag) -> NbtTag {
    match tag {
        NbtTag::Compound(inner) => NbtTag::Compound(canonical(inner)),
        NbtTag::List(items) => NbtTag::List(items.iter().map(canonical_tag).collect()),
        other => other.clone(),
    }
}

pub(crate) fn fnv(entries: &[([i32; 3], u32)]) -> u64 {
    let bytes: Vec<u8> = entries
        .iter()
        .flat_map(|&([x, y, z], index)| [x, y, z, index as i32])
        .flat_map(i32::to_le_bytes)
        .collect();
    fnv1a(&bytes)
}

pub(crate) fn written(writes: &[(BlockPos, VoxelId)]) -> Vec<(BlockPos, VoxelId)> {
    let mut last: HashMap<BlockPos, VoxelId> = HashMap::new();
    let mut order: Vec<BlockPos> = Vec::new();
    for &(pos, state) in writes {
        if last.insert(pos, state).is_none() {
            order.push(pos);
        }
    }
    order
        .into_iter()
        .filter_map(|pos| last.get(&pos).map(|state| (pos, *state)))
        .collect()
}

fn palette_index() -> Checked<&'static HashMap<VoxelId, u32>> {
    static INDEX: LazyLock<Checked<HashMap<VoxelId, u32>>> = LazyLock::new(|| {
        Ok(dump()?
            .palette
            .iter()
            .enumerate()
            .map(|(index, text)| (resolve(&parse_state(text)), index as u32))
            .collect())
    });
    INDEX
        .as_ref()
        .map_err(|fault| Fault::new(format!("{fault:?}")))
}

pub(crate) fn region(min: BlockPos, max: BlockPos, floor: u8) -> Checked<BoxRegion> {
    let world = WorldStates::clone(
        mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::world_states(),
    );
    let air = world.air_states.clone();
    let fluid = world.any_fluid.clone();
    let state = |block: &str| -> Checked<VoxelId> {
        let default = corpus()
            .default_state(block)
            .or_fault(format!("the corpus holds {block}"))?;
        Ok(VoxelId::from(default.number()))
    };
    let region = BoxRegion::new(min, max, world.air);
    let mut region = match floor {
        0 => region.floor(63, state("minecraft:dirt")?),
        1 => region
            .floor(63, state("minecraft:water")?)
            .floor(60, state("minecraft:stone")?),
        _ => region
            .floor(63, state("minecraft:lava")?)
            .floor(60, state("minecraft:stone")?),
    };
    region.world = world;
    Ok(
        region.with_height(move |blocks: &BoxVolume, kind: HeightmapName, x, z| {
            let sees_through_fluid = matches!(
                kind,
                HeightmapName::OceanFloorWg | HeightmapName::OceanFloor
            );
            let (min, max) = (blocks.bounds().min, blocks.bounds().max);
            (min.y..=max.y)
                .rev()
                .find(|&y| {
                    let state = blocks.voxel(BlockPos::new(x, y, z)).number() as usize;
                    !air.contains(state) && !(sees_through_fluid && fluid.contains(state))
                })
                .map_or(min.y, |y| y + 1)
        }),
    )
}

struct Outcome {
    placed: bool,
    writes: Vec<(BlockPos, VoxelId)>,
    entities: Vec<TypedBlockEntity>,
    rng: [i64; 2],
}

fn entity_fault(label: &str, expected: &DumpPlacement, got: &Outcome) -> Option<String> {
    let mut ours: Vec<&TypedBlockEntity> = got.entities.iter().collect();
    ours.sort_by_key(|entity| entity.position().to_array());
    if ours.len() != expected.entities.len() {
        return Some(format!(
            "block entities: want {} ({}), got {} ({})",
            expected.entities.len(),
            expected
                .entities
                .iter()
                .map(|entity| format!("{} at {:?}", entity.type_id, entity.pos))
                .collect::<Vec<_>>()
                .join(", "),
            ours.len(),
            ours.iter()
                .map(|entity| format!("{} at {:?}", id_of(entity), entity.position().to_array()))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    for (theirs, mine) in expected.entities.iter().zip(&ours) {
        let encoded = match to_nbt_compound(mine) {
            Ok(encoded) => encoded,
            Err(error) => {
                return Some(format!(
                    "block entity of {label} does not serialise: {error}"
                ));
            }
        };
        if encoded.get_string("id") != Some(theirs.type_id.as_str())
            || mine.position().to_array() != theirs.pos
        {
            return Some(format!(
                "block entity: want {} at {:?}, got {} at {:?}",
                theirs.type_id,
                theirs.pos,
                id_of(mine),
                mine.position().to_array()
            ));
        }
        let (want, got) = (canonical(&theirs.nbt), canonical(&encoded));
        if want != got {
            return Some(format!(
                "block entity {} at {:?}:\n  want {want:?}\n  got  {got:?}",
                theirs.type_id, theirs.pos
            ));
        }
    }
    None
}

fn compare(label: &str, expected: &DumpPlacement, got: &Outcome) -> Vec<String> {
    let mut faults = Vec::new();
    let fault = |faults: &mut Vec<String>, what: String| faults.push(format!("{label}: {what}"));
    if got.placed != expected.placed {
        fault(
            &mut faults,
            format!("placed: want {}, got {}", expected.placed, got.placed),
        );
    }
    let written = written(&got.writes);
    let palette = match palette_index() {
        Ok(palette) => palette,
        Err(fault) => return vec![format!("{label}: {fault:?}")],
    };
    let mut entries = Vec::with_capacity(written.len());
    let mut unknown = Vec::new();
    for (pos, state) in &written {
        match palette.get(state) {
            Some(index) => entries.push((pos.to_array(), *index)),
            None => unknown.push(format!("{} at {:?}", state_named(*state), pos.to_array())),
        }
    }
    if let Some(first) = unknown.first() {
        fault(
            &mut faults,
            format!(
                "{} states outside the oracle's palette, first {first}",
                unknown.len()
            ),
        );
    }
    if written.len() as u32 != expected.count {
        fault(
            &mut faults,
            format!("count: want {}, got {}", expected.count, written.len()),
        );
    }
    if let Some(full) = &expected.full {
        if let Some((at, (want, got))) = full
            .iter()
            .zip(&entries)
            .enumerate()
            .find(|(_, (want, got))| want != got)
        {
            fault(
                &mut faults,
                format!(
                    "entry {at}: want {} at {:?}, got {} at {:?}",
                    palette_name(want.1),
                    want.0,
                    palette_name(got.1),
                    got.0
                ),
            );
        }
    } else if faults.is_empty() && fnv(&entries) != expected.hash {
        fault(&mut faults, "hash differs with the same count".to_owned());
    }

    if let Some(what) = entity_fault(label, expected, got) {
        fault(&mut faults, what);
    }
    if got.rng != expected.rng {
        fault(
            &mut faults,
            format!(
                "random after placement: want {:?}, got {:?}",
                expected.rng, got.rng
            ),
        );
    }
    faults
}

fn element_key(
    frozen: &mcrs_minecraft_worldgen_structure::frozen::FrozenStructures,
) -> Checked<Vec<(CaseKey, ElementId)>> {
    let template_named: BTreeMap<u32, &ResourceLocationBuf> = frozen
        .template_ids
        .iter()
        .map(|(id, template)| (template.0, id))
        .collect();
    let mut keys = Vec::new();
    for (index, element) in frozen.elements.iter().enumerate() {
        let FrozenElement::Single {
            template,
            legacy,
            processors,
            projection,
            ..
        } = element
        else {
            continue;
        };
        let processors = match processors {
            Holder::Reference(id) => format!("ref:{id}"),
            Holder::Inline(list) => {
                assert!(
                    processor_list(list).is_empty(),
                    "element {index}: a non-empty inline processor list"
                );
                "inline".to_owned()
            }
        };
        let template_name = template_named
            .get(&template.0)
            .or_fault(format!("element {index}: a template without an id"))?;
        keys.push((
            (
                template_name.to_string(),
                processors,
                *projection as u8,
                u8::from(*legacy),
            ),
            ElementId(index as u32),
        ));
    }
    Ok(keys)
}

fn assert_same_keys(kind: &str, ours: &BTreeSet<CaseKey>, theirs: &BTreeSet<CaseKey>) {
    let missing: Vec<_> = theirs.difference(ours).collect();
    let extra: Vec<_> = ours.difference(theirs).collect();
    let missing_head: Vec<_> = missing.iter().take(5).collect();
    let extra_head: Vec<_> = extra.iter().take(5).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "{kind} cases: {} only in the fixture ({:?}), {} only here ({:?})",
        missing.len(),
        missing_head,
        extra.len(),
        extra_head
    );
}

fn report(faults: &[String], placements: usize) {
    let head: Vec<&str> = faults.iter().take(20).map(String::as_str).collect();
    assert!(
        faults.is_empty(),
        "{} of {placements} placements differ; the first 20:\n{}",
        faults.len(),
        head.join("\n")
    );
}

fn feature_key(feature: &Feature) -> Option<CaseKey> {
    let ids = |ids: &[ResourceLocationBuf]| {
        ids.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",")
    };
    let processors_key = |processors: Option<&Holder<_>>| match processors {
        Some(Holder::Reference(id)) => format!("ref:{id}"),
        Some(Holder::Inline(_)) => "inline".to_owned(),
        None => "none".to_owned(),
    };
    let (templates, processors) = match feature {
        Feature::Template {
            templates,
            processors,
        } => (
            templates
                .iter()
                .map(|entry| entry.data.id.to_string())
                .collect::<Vec<_>>()
                .join(","),
            processors_key(processors.as_ref()),
        ),
        Feature::Fossil {
            fossil_structures,
            overlay_structures,
            fossil_processors,
            overlay_processors,
            ..
        } => (
            format!(
                "{};{}",
                ids(&fossil_structures.0),
                ids(&overlay_structures.0)
            ),
            format!(
                "{};{}",
                processors_key(Some(fossil_processors)),
                processors_key(Some(overlay_processors))
            ),
        ),
        _ => return None,
    };
    Some((templates, processors, 0, 0))
}

pub(crate) fn feature_program(node: &Feature) -> Checked<FeatureProgram> {
    let tables = one_step(
        vec![Arc::new(CompiledPlacedFeature {
            id: None,
            placed: PlacedFeature {
                feature: Holder::Inline(Box::new(node.clone())),
                placement: Vec::new(),
            },
        })],
        BIOME,
    );
    Ok(build_program_with(
        &tables,
        corpus_features(),
        &biome_registry(&[BIOME])?,
        WORLD_SEED,
        None,
    ))
}

fn portal_processors(key: &str) -> Checked<Vec<StructureProcessor>> {
    let fields: BTreeMap<&str, &str> = key
        .strip_prefix("portal:")
        .or_fault(format!("{key} is a portal key"))?
        .split(',')
        .map(|field| field.split_once('=').unwrap_or(("placement", field)))
        .collect();
    let field = |name: &str| -> Checked<&str> {
        fields
            .get(name)
            .copied()
            .or_fault(format!("{key} names {name}"))
    };
    let flag = |name: &str| -> Checked<bool> { Ok(field(name)? == "true") };
    let (cold, air_pocket, blackstone) = (flag("cold")?, flag("air_pocket")?, flag("blackstone")?);
    let mossiness: f32 = field("mossiness")?.parse()?;
    let state = |name: &str| -> Checked<_> { Ok(BlockState::minecraft(name)?) };
    let block = |source: &str| -> Checked<ResourceLocationBuf> {
        Ok(ResourceLocationBuf::minecraft(source)?)
    };
    let replace =
        |source: &str, probability: Option<f32>, target: &str| -> Checked<ProcessorRule> {
            Ok(ProcessorRule {
                input_predicate: match probability {
                    Some(probability) => RuleTest::RandomBlockMatch {
                        block: block(source)?,
                        probability,
                    },
                    None => RuleTest::BlockMatch {
                        block: block(source)?,
                    },
                },
                location_predicate: RuleTest::AlwaysTrue,
                position_predicate: None,
                output_state: state(target)?,
                block_entity_modifier: None,
            })
        };
    let lava = if field("placement")? == "on_ocean_floor" {
        replace("lava", None, "magma_block")?
    } else if cold {
        replace("lava", None, "netherrack")?
    } else {
        replace("lava", Some(0.2), "magma_block")?
    };
    let mut rules = vec![replace("gold_block", Some(0.3), "air")?, lava];
    if !cold {
        rules.push(replace("netherrack", Some(0.07), "magma_block")?);
    }
    let ignored = if air_pocket {
        vec![state("structure_block")?]
    } else {
        vec![state("air")?, state("structure_block")?]
    };
    let mut list = vec![
        StructureProcessor::BlockIgnore { blocks: ignored },
        StructureProcessor::Rule { rules },
        StructureProcessor::BlockAge {
            mossiness: f64::from(mossiness),
        },
        StructureProcessor::ProtectedBlocks {
            value: mcrs_minecraft_registries::KeySet::Tag(TagKeyBuf::from_location(
                rl!("minecraft:features_cannot_replace").to_buf(),
            )),
        },
        StructureProcessor::LavaSubmergedBlock,
    ];
    if blackstone {
        list.push(StructureProcessor::BlackstoneReplace);
    }
    Ok(list)
}

#[test]
fn every_state_has_the_block_entity_type_of_its_block() -> Checked {
    let mut types = block_entity_types()?;
    types.insert("minecraft:moving_piston", "minecraft:piston");
    let blocks = &blocks().0;
    let expected: BTreeSet<(&str, Option<&str>)> = blocks
        .blocks()
        .iter()
        .map(|block| {
            let name = block.identifier.as_str();
            (name, types.get(name).copied())
        })
        .collect();
    assert_eq!(
        expected.iter().filter(|(_, kind)| kind.is_some()).count(),
        types.len(),
        "every row of the census names a block"
    );
    let actual: BTreeSet<(&str, Option<&str>)> = blocks
        .states()
        .filter_map(|id| {
            let kind = blocks.state(id).block_entity;
            Some((
                blocks.owner(id)?.identifier.as_str(),
                kind.map(BlockEntityType::as_static_str),
            ))
        })
        .collect();
    assert_eq!(actual, expected);
    Ok(())
}

mod exhaustive {
    use super::*;

    #[test]
    fn the_block_entity_types_the_loot_seeded_kinds_and_every_template_id_are_pinned() -> Checked {
        let dump = dump()?;
        assert_eq!(
            BlockEntityType::ENTRIES
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            dump.types,
            "the block entity type order is the registry's"
        );
        let type_of = block_entity_types()?;
        let mut seeded: BTreeSet<&str> = BTreeSet::new();
        for (_, kind, loot_seeded) in &dump.blocks {
            if *loot_seeded {
                seeded.insert(kind);
            }
        }
        for id in TypedBlockEntity::KINDS
            .iter()
            .map(|kind| kind.as_static_str())
        {
            assert!(
                dump.types.iter().any(|t| t == id),
                "{id} is not a registered block entity type"
            );
        }
        assert_eq!(
            seeded,
            BlockEntityType::ALL
                .iter()
                .filter(|kind| is_loot_container(**kind))
                .map(|kind| kind.as_static_str())
                .collect::<BTreeSet<_>>(),
            "every loot-seeded kind is listed, described or not"
        );

        let frozen = frozen_shared();
        let mut checked = 0;
        for template in &frozen.templates {
            for (block, nbt) in template.palettes.iter().flat_map(FrozenPalette::iter) {
                let Some(nbt) = nbt else { continue };
                let block_id = block_name(block.state).or_fault("a template block has an owner")?;
                assert_eq!(
                    nbt.compound.get_string("id"),
                    type_of.get(block_id).copied(),
                    "{block_id} at {:?}",
                    block.pos
                );
                checked += 1;
            }
        }
        assert!(checked > 1000, "only {checked} block entities checked");
        Ok(())
    }

    #[test]
    fn every_block_state_rotates_and_mirrors_as_the_reference_does() -> Checked {
        let dump = dump()?;
        let mut resolved: HashMap<&str, VoxelId> = HashMap::new();
        let mut resolve_text = |text: &'static str| {
            *resolved
                .entry(text)
                .or_insert_with(|| resolve(&parse_state(text)))
        };
        let census: HashMap<VoxelId, [VoxelId; 5]> = dump
            .rotations
            .iter()
            .map(|row| {
                let [state, cw, half, ccw, left_right, front_back] =
                    row.map(|index| resolve_text(dump.rotation_palette[index as usize].as_str()));
                (state, [cw, half, ccw, left_right, front_back])
            })
            .collect();
        assert_eq!(
            census.len(),
            dump.rotations.len(),
            "two census rows resolve to one state"
        );

        let turns = [
            Rotation::Clockwise90,
            Rotation::Clockwise180,
            Rotation::Counterclockwise90,
        ];
        let mirrors = [Mirror::LeftRight, Mirror::FrontBack];
        let mut mismatches = Vec::new();
        for id in 0..corpus().state_count() {
            let state = VoxelId(id as u16);
            let expected = census.get(&state).copied().unwrap_or([state; 5]);
            let got = turns
                .map(|turn| {
                    mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::world_states()
                        .rotate_state(state, turn)
                })
                .into_iter()
                .chain(mirrors.map(|mirror| {
                    mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::world_states()
                        .mirror_state(state, mirror)
                }));
            let labels = ["cw90", "cw180", "ccw90", "left_right", "front_back"];
            for ((label, want), got) in labels.iter().zip(expected).zip(got) {
                if got != want {
                    mismatches.push(format!(
                        "{} {label}: want {}, got {}",
                        state_named(state),
                        state_named(want),
                        state_named(got)
                    ));
                }
            }
        }
        assert!(
            mismatches.is_empty(),
            "{} states rotate or mirror differently; the first 20:\n{}",
            mismatches.len(),
            mismatches[..mismatches.len().min(20)].join("\n")
        );
        Ok(())
    }

    #[test]
    fn every_pool_element_places_as_the_reference_does() -> Checked {
        let dump = dump()?;
        let program = program()?;
        let frozen = frozen_shared();
        let mut by_key: BTreeMap<CaseKey, ElementId> = BTreeMap::new();
        for (key, element) in element_key(frozen)? {
            by_key.entry(key).or_insert(element);
        }
        let fixture_keys: BTreeSet<CaseKey> = dump
            .cases
            .iter()
            .filter(|case| case.kind == 0)
            .map(|case| case.key.clone())
            .collect();
        assert_same_keys("pool", &by_key.keys().cloned().collect(), &fixture_keys);

        let mut faults = Vec::new();
        let mut placements = 0;
        for case in dump.cases.iter().filter(|case| case.kind == 0) {
            let element = by_key[&case.key];
            let rotation = Rotation::ALL[case.rotation as usize];
            let liquid = match case.liquid {
                0 => LiquidSettings::ApplyWaterlogging,
                _ => LiquidSettings::IgnoreWaterlogging,
            };
            for placement in &case.placements {
                placements += 1;
                let label = format!(
                    "{} {} projection {} legacy {} rotation {rotation:?} liquid {liquid:?} floor {} seed {}",
                    case.key.0, case.key.1, case.key.2, case.key.3, placement.floor, placement.seed
                );
                let mut region = region(
                    BlockPos::new(-48, -64, -48),
                    BlockPos::new(63, 319, 63),
                    placement.floor,
                )?;
                let world = region.world.clone();
                let mut buffers = FeatureBuffers::default();
                let mut run = program.run(&mut buffers.nested, &mut buffers.ore, &mut buffers.tree);
                let mut rng = WorldgenRandom::new(placement.seed as u64);
                let mut denied = DeniedAccesses::default();
                let placed = place_element(
                    program,
                    &mut run,
                    &mut Site {
                        volume: &mut region,
                        states: &world,
                        denied: &mut denied,
                        rng: &mut rng,
                    },
                    element,
                    IVec3::from_array(case.position),
                    IVec3::from_array(case.reference),
                    rotation,
                    case.clip,
                    liquid,
                );
                let entities = std::mem::take(&mut region.block_entities)
                    .iter()
                    .map(|entity| TypedBlockEntity::from_compound(entity.saved()).unwrap())
                    .collect::<Vec<_>>();
                let outcome = Outcome {
                    placed,
                    writes: region.writes,
                    entities,
                    rng: [rng.next_java_long(), rng.next_java_long()],
                };
                faults.extend(compare(&label, placement, &outcome));
            }
        }
        report(&faults, placements);
        Ok(())
    }

    #[test]
    fn every_template_feature_places_as_the_reference_does() -> Checked {
        let dump = dump()?;
        let mut nodes: BTreeMap<CaseKey, Feature> = BTreeMap::new();
        for feature in corpus_features().features.values() {
            mcrs_minecraft_worldgen_generator_fixtures::feature_programs::for_each_feature(
                feature,
                &mut |node| {
                    if let Some(key) = feature_key(node) {
                        nodes.entry(key).or_insert_with(|| node.clone());
                    }
                },
            );
        }
        let fixture_keys: BTreeSet<CaseKey> = dump
            .cases
            .iter()
            .filter(|case| case.kind == 1)
            .map(|case| case.key.clone())
            .collect();
        assert_same_keys("feature", &nodes.keys().cloned().collect(), &fixture_keys);

        let mut faults = Vec::new();
        let mut placements = 0;
        for case in dump.cases.iter().filter(|case| case.kind == 1) {
            let program = feature_program(&nodes[&case.key])?;
            let generator = program
                .generator_at(0, 0)
                .unwrap_or_else(|| panic!("{:?} compiled to no generator", case.key));
            for placement in &case.placements {
                placements += 1;
                let label = format!(
                    "{} {} floor {} seed {} (drew {} rotation {} at {:?})",
                    case.key.0,
                    case.key.1,
                    placement.floor,
                    placement.seed,
                    placement.template_drawn,
                    placement.rotation_drawn,
                    placement.pos
                );
                let mut region = region(
                    BlockPos::new(-16, -64, -16),
                    BlockPos::new(31, 319, 31),
                    placement.floor,
                )?;
                let world = region.world.clone();
                let mut buffers = FeatureBuffers::default();
                let mut run = program.run(&mut buffers.nested, &mut buffers.ore, &mut buffers.tree);
                let mut rng = WorldgenRandom::new(placement.seed as u64);
                let mut denied = DeniedAccesses::default();
                let placed = generator.place(
                    &mut run,
                    &mut Site {
                        volume: &mut region,
                        states: &world,
                        denied: &mut denied,
                        rng: &mut rng,
                    },
                    IVec3::from_array(case.position).into(),
                    &|_| true,
                );
                let entities = std::mem::take(&mut region.block_entities)
                    .iter()
                    .map(|entity| TypedBlockEntity::from_compound(entity.saved()).unwrap())
                    .collect::<Vec<_>>();
                let outcome = Outcome {
                    placed,
                    writes: region.writes,
                    entities,
                    rng: [rng.next_java_long(), rng.next_java_long()],
                };
                faults.extend(compare(&label, placement, &outcome));
            }
        }
        report(&faults, placements);
        Ok(())
    }

    #[test]
    fn every_ruined_portal_chain_places_as_the_reference_does() -> Checked {
        let dump = dump()?;
        let registries = biome_registry(&[BIOME]).unwrap();
        let resolver = mcrs_minecraft_worldgen_generator::resolver::Resolver::new(
            &blocks().0,
            &registries,
            WORLD_SEED,
            &[],
            &mcrs_minecraft_worldgen_generator_fixtures::feature_programs::corpus_features()
                .block_state_providers,
        )
        .expect("the corpus resolves");
        let mut templates: BTreeMap<
            &str,
            mcrs_minecraft_worldgen_feature::template::FrozenTemplate,
        > = BTreeMap::new();
        let mut faults = Vec::new();
        let mut placements = 0;
        let cases: Vec<&DumpCase> = dump.cases.iter().filter(|case| case.kind == 2).collect();
        for case in cases {
            let template = templates
                .entry(case.key.0.as_str())
                .or_insert_with(|| freeze(&case.key.0).1);
            let chain = compile_chain(
                &portal_processors(&case.key.1)?,
                ChainKind::Feature,
                &resolver,
                WORLD_SEED,
            )
            .unwrap_or_else(|error| panic!("{}: {error}", case.key.1));
            let rotation = Rotation::ALL[case.rotation as usize];
            let mirror = Mirror::ALL[case.mirror as usize];
            let position = IVec3::from_array(case.position);
            let palette = LegacyRandom::new(block_pos_seed(position))
                .next_i32_bound(template.palettes.len() as i32) as usize;
            for placement in &case.placements {
                placements += 1;
                let label = format!(
                    "{} {} rotation {rotation:?} mirror {mirror:?} floor {} seed {}",
                    case.key.0, case.key.1, placement.floor, placement.seed
                );
                let mut region = region(
                    BlockPos::new(-48, -64, -48),
                    BlockPos::new(63, 319, 63),
                    placement.floor,
                )?;
                let world = region.world.clone();
                let mut rng = WorldgenRandom::new(placement.seed as u64);
                let mut denied = DeniedAccesses::default();
                let placed = place_template(
                    &Placement {
                        template,
                        jigsaws: &[],
                        palette,
                        position,
                        reference: IVec3::from_array(case.reference),
                        rotation,
                        mirror,
                        pivot: IVec3::from_array(case.pivot),
                        random: SettingsRandom::Positional,
                        clip: case.clip,
                        chain: &chain,
                        liquid: LiquidSettings::ApplyWaterlogging,
                        entities: EntitySpawning::Skip,
                    },
                    &mut Site {
                        volume: &mut region,
                        states: &world,
                        denied: &mut denied,
                        rng: &mut rng,
                    },
                    &mut Vec::new(),
                );
                let outcome = Outcome {
                    placed,
                    entities: std::mem::take(&mut region.block_entities)
                        .iter()
                        .map(|entity| TypedBlockEntity::from_compound(entity.saved()).unwrap())
                        .collect::<Vec<_>>(),
                    writes: region.writes,
                    rng: [rng.next_java_long(), rng.next_java_long()],
                };
                faults.extend(compare(&label, placement, &outcome));
            }
        }
        report(&faults, placements);
        Ok(())
    }
}
