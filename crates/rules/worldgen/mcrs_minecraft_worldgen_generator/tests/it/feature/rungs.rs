use crate::fault::Checked;
use crate::fault::OrFault;
use mcrs_minecraft_resource::ResourceLocationBuf;
use std::collections::BTreeMap;
use std::sync::Arc;

use fixedbitset::FixedBitSet;
use mcrs_minecraft_block_predicate::provider::Holder;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_worldgen_feature::compile::{CompiledPlacedFeature, FeatureSteps};
use mcrs_minecraft_worldgen_feature::placement::PlacementModifier;
use mcrs_minecraft_worldgen_feature::proto::PlacedFeature;
use mcrs_voxel::ColumnPos;

use mcrs_minecraft_worldgen_generator::features::FeatureTables;
use mcrs_minecraft_worldgen_staging::{Decoration, FilledSnapshot};

use mcrs_minecraft_registry_fixtures::blocks;
use mcrs_minecraft_registry_fixtures::corpus_state_of;
use mcrs_minecraft_worldgen_generator::generate_area;
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::TEMPERATE;

const BIOME: &str = "minecraft:badlands";
const SEED: u64 = 0x1a2e;

const LAKE: &str = r#"[
  { "type": "minecraft:in_square" },
  { "type": "minecraft:heightmap", "heightmap": "WORLD_SURFACE_WG" },
  { "type": "minecraft:biome" }
]"#;

const PLANTS: &str = r#"[
  { "type": "minecraft:count", "count": 48 },
  { "type": "minecraft:in_square" },
  { "type": "minecraft:heightmap", "heightmap": "MOTION_BLOCKING" },
  { "type": "minecraft:biome" },
  { "type": "minecraft:block_predicate_filter",
    "predicate": { "type": "minecraft:matching_block_tag", "tag": "minecraft:air" } }
]"#;

fn tables() -> Checked<FeatureTables> {
    const LAKES: usize = 1;
    const VEGETAL: usize = 9;
    const STEPS: usize = 11;

    let entry = |id: &str, placement: &str| -> Checked<Arc<CompiledPlacedFeature>> {
        Ok(Arc::new(CompiledPlacedFeature {
            id: Some(ResourceLocationBuf::read(id)?),
            placed: PlacedFeature {
                feature: Holder::Reference(ResourceLocationBuf::read(id)?),
                placement: serde_json::from_str::<Vec<PlacementModifier>>(placement)?,
            },
        }))
    };

    let mut steps: Vec<Vec<Arc<CompiledPlacedFeature>>> = vec![Vec::new(); STEPS];
    steps
        .get_mut(LAKES)
        .or_fault("the lakes step exists")?
        .push(entry("minecraft:lake_lava", LAKE)?);
    steps
        .get_mut(VEGETAL)
        .or_fault("the vegetal step exists")?
        .push(entry("minecraft:dead_bush", PLANTS)?);

    let mut next_token = 0;
    let token: Vec<Vec<usize>> = steps
        .iter()
        .map(|step| {
            step.iter()
                .map(|_| {
                    next_token += 1;
                    next_token - 1
                })
                .collect()
        })
        .collect();
    let carried: Vec<FixedBitSet> = steps
        .iter()
        .map(|step| {
            let mut bits = FixedBitSet::with_capacity(step.len());
            bits.insert_range(..);
            bits
        })
        .collect();

    Ok(FeatureTables {
        features: FeatureSteps {
            steps,
            token,
            per_biome: vec![carried],
        },
        biome_order: vec![ResourceLocationBuf::read(BIOME)?],
        climate: BTreeMap::from([(ResourceLocationBuf::read(BIOME)?, TEMPERATE)]),
    })
}

fn state_of(name: &str) -> Checked<VoxelId> {
    let state = blocks()
        .0
        .default_state(name)
        .or_fault(format!("the corpus holds {name}"))?;
    Ok(VoxelId::from(state.number()))
}

fn named(state: VoxelId) -> Checked<&'static str> {
    let id = corpus_state_of(state).or_fault("a voxel of the region is a state of the corpus")?;
    let block = blocks()
        .0
        .owner(id)
        .or_fault("a state of the corpus has an owner")?;
    Ok(block.identifier.as_str())
}

fn block_at(column: &FilledSnapshot, x: usize, y: i32, z: usize) -> Checked<VoxelId> {
    let Some(slot) = column.slot(y) else {
        return Ok(VoxelId::default());
    };
    let section = column
        .sections
        .get(slot)
        .or_fault("a slot names a section")?;
    let Some((palette, _)) = section else {
        return Ok(VoxelId::default());
    };
    palette
        .0
        .get(x, (y & 0xF) as usize, z)
        .or_fault("the palette holds the cell")
}

#[test]
fn a_plant_never_grows_on_a_lake_a_neighbour_dug() -> Checked {
    let (ctx, _) = mcrs_minecraft_worldgen_generator_fixtures::trees::dimension_over(
        BIOME,
        Arc::new(tables()?),
        SEED,
    );
    assert_eq!(
        ctx.decoration.rung_count(),
        2,
        "the lakes step and the vegetal step are cut into rungs of their own"
    );

    let region = generate_area(
        &ctx.terrain,
        ctx.structures.as_deref(),
        &ctx.decoration,
        ColumnPos::new(-1, -1),
        ColumnPos::new(1, 1),
    )?;
    let lava = state_of("minecraft:lava")?;
    let plant = state_of("minecraft:dead_bush")?;

    let supports = super::trees::tag_states("minecraft:supports_dry_vegetation")?;
    let (mut lakes, mut plants, mut unsupported) = (0usize, 0usize, Vec::new());
    for column in region.values() {
        let bottom = column.y_sections[0] * 16;
        let top = bottom + column.y_sections.len() as i32 * 16;
        for y in bottom..top {
            for x in 0..16 {
                for z in 0..16 {
                    let state = block_at(column, x, y, z)?;
                    if state == lava {
                        lakes += 1;
                    }
                    if state != plant {
                        continue;
                    }
                    plants += 1;
                    let below = block_at(column, x, y - 1, z)?;
                    if !supports.contains(below.0 as usize) {
                        unsupported.push((column.col, x, y, z, named(below)?));
                    }
                }
            }
        }
    }

    assert!(lakes > 0, "no lake was dug, so nothing was under test");
    assert!(plants > 0, "no plant grew, so nothing was under test");
    let sample: Vec<_> = unsupported.iter().take(8).collect();
    assert!(
        unsupported.is_empty(),
        "{} of {plants} plants stand on nothing that holds them, e.g. {sample:?}",
        unsupported.len()
    );
    Ok(())
}
