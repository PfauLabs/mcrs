use crate::fault::Checked;
use crate::fault::OrFault;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_generator_fixtures::trees::CHECKPOINT;
use mcrs_minecraft_worldgen_generator_fixtures::trees::dimension_over;
use mcrs_minecraft_worldgen_generator_fixtures::trees::tree_dimension;
use mcrs_minecraft_worldgen_generator_fixtures::trees::tree_tables;

use mcrs_minecraft_resource::TagKeyBuf;

use std::collections::BTreeMap;

use std::sync::Arc;

use fixedbitset::FixedBitSet;

use mcrs_minecraft_chunk::VoxelId;

use mcrs_minecraft_worldgen_feature::compile::CompiledPlacedFeature;

use mcrs_minecraft_worldgen_feature::proto::PlacedFeature;

use mcrs_voxel::ColumnPos;

use mcrs_minecraft_worldgen_generator::features::FeatureTables;

use mcrs_minecraft_worldgen_generator::generate_area;

use mcrs_minecraft_registry_fixtures::blocks;

pub(crate) fn tag_states(tag: &str) -> Checked<FixedBitSet> {
    let mut mask = FixedBitSet::with_capacity(blocks().0.state_count());
    let tags = mcrs_minecraft_registry_fixtures::block_tags().or_fault("the block tags load")?;
    let loaded = tags
        .id(&TagKeyBuf::from_location(ResourceLocationBuf::read(tag)?))
        .or_fault(format!("{tag} is not loaded"))?;
    for id in tags.members(loaded) {
        let index = id.index();
        let entry = blocks()
            .0
            .blocks()
            .get(index)
            .or_fault(format!("block {index} of {tag} is in the corpus"))?;
        for state in (0..entry.state_count).filter_map(|offset| entry.state_at(offset)) {
            mask.insert(state.index());
        }
    }
    Ok(mask)
}

pub(crate) struct Census {
    pub logs: usize,
    pub leaves: usize,
    pub trunks: usize,
}

pub(crate) fn decorate_region(
    biome: &str,
    placed_id: &str,
    seed: u64,
    centre: ColumnPos,
    radius: i32,
) -> Checked<BTreeMap<ColumnPos, Census>> {
    let (ctx, y_sections) = tree_dimension(biome, placed_id, seed);
    let logs = tag_states("minecraft:logs")?;
    let leaves = tag_states("minecraft:leaves")?;
    let region = generate_area(
        &ctx.terrain,
        ctx.structures.as_deref(),
        &ctx.decoration,
        ColumnPos::new(centre.x - radius, centre.z - radius),
        ColumnPos::new(centre.x + radius, centre.z + radius),
    )?;

    let height = y_sections.len() * 16;
    let mut censuses = BTreeMap::new();
    for (col, merged) in region {
        let mut column = vec![VoxelId::default(); height * 256];
        for (slot, section) in merged.sections.iter().enumerate() {
            let Some((palette, _)) = section else {
                continue;
            };
            for index in 0..4096 {
                let (x, y, z) = (index & 15, index >> 8, (index >> 4) & 15);
                let cell = column
                    .get_mut((slot * 16 + y) * 256 + z * 16 + x)
                    .or_fault("the column holds the cell of a section")?;
                *cell = palette
                    .get_cell(x, y, z)
                    .or_fault("the palette holds the cell")?;
            }
        }
        let holds = |mask: &FixedBitSet, state: VoxelId| mask.contains(state.0 as usize);
        let state_at = |index: usize| {
            column
                .get(index)
                .copied()
                .or_fault("the column holds the cell")
        };
        let mut census = Census {
            logs: 0,
            leaves: 0,
            trunks: 0,
        };
        for y in 0..height {
            for cell in 0..256 {
                let state = state_at(y * 256 + cell)?;
                if holds(&leaves, state) {
                    census.leaves += 1;
                }
                if !holds(&logs, state) {
                    continue;
                }
                census.logs += 1;
                let below = match y.checked_sub(1) {
                    Some(below) => holds(&logs, state_at(below * 256 + cell)?),
                    None => false,
                };
                if !below {
                    census.trunks += 1;
                }
            }
        }
        censuses.insert(col, census);
    }
    Ok(censuses)
}

const SEEDS: [u64; 4] = [4242, 7331, 0xC0FFEE, 987654321];

const RADIUS: i32 = 2;

mod exhaustive {
    use super::*;

    #[test]
    fn plains_forest_and_taiga_decorate_within_their_measured_band() -> Checked {
        const BANDS: [(&str, usize, usize, usize); 3] = [
            ("minecraft:plains", 0, 40, 4),
            ("minecraft:forest", 20, 400, 200),
            ("minecraft:taiga", 20, 400, 200),
        ];

        for ((biome, placed), (named, low, high, least_total)) in CHECKPOINT.iter().zip(BANDS) {
            assert_eq!(*biome, named);
            let mut total = 0;
            for seed in SEEDS {
                let region = decorate_region(biome, placed, seed, ColumnPos::new(0, 0), RADIUS)?;
                let trunks: usize = region.values().map(|census| census.trunks).sum();
                let leaves: usize = region.values().map(|census| census.leaves).sum();
                assert!(
                    trunks == 0 || leaves > 0,
                    "{biome} at seed {seed}: {trunks} trunks beside {leaves} leaves"
                );
                assert!(
                    (low..=high).contains(&trunks),
                    "{biome} at seed {seed}: {trunks} trunks over {} columns, outside \
                     the measured band {low}..={high}",
                    (2 * RADIUS + 1) * (2 * RADIUS + 1)
                );
                total += trunks;
            }
            assert!(
                total >= least_total,
                "{biome} decorated {total} trunks over the four seeds, under {least_total}"
            );
        }
        Ok(())
    }
}

fn bee_tables() -> Checked<FeatureTables> {
    let mut tables = tree_tables("minecraft:plains", "minecraft:fancy_oak_bees");
    let placement: Vec<mcrs_minecraft_worldgen_feature::placement::PlacementModifier> =
        serde_json::from_str(
            r#"[{"type":"minecraft:heightmap","heightmap":"OCEAN_FLOOR"},
                {"type":"minecraft:block_predicate_filter",
                 "predicate":{"type":"minecraft:would_survive",
                              "state":"minecraft:oak_sapling"}}]"#,
        )?;
    let slot = tables
        .features
        .steps
        .get_mut(0)
        .and_then(|step| step.get_mut(0))
        .or_fault("the tree tables place one feature")?;
    let feature = slot.placed.feature.clone();
    *slot = Arc::new(CompiledPlacedFeature {
        id: Some(ResourceLocationBuf::read("minecraft:fancy_oak_bees")?),
        placed: PlacedFeature { feature, placement },
    });
    Ok(tables)
}

#[test]
fn a_generated_bee_nest_carries_its_occupants() -> Checked {
    use mcrs_minecraft_block_entity::{BEE_MIN_TICKS_IN_HIVE, GeneratedBlockEntity};

    let (ctx, _) = dimension_over("minecraft:plains", Arc::new(bee_tables()?), 4242);

    let region = generate_area(
        &ctx.terrain,
        ctx.structures.as_deref(),
        &ctx.decoration,
        ColumnPos::new(-1, -1),
        ColumnPos::new(1, 1),
    )?;
    let nests: Vec<GeneratedBlockEntity> = region
        .values()
        .flat_map(|merged| merged.block_entities.iter().cloned())
        .collect();
    assert!(
        !nests.is_empty(),
        "nine columns of a tree whose beehive always fires produced no nest"
    );
    for nest in &nests {
        let GeneratedBlockEntity::Beehive { bees, .. } = nest else {
            panic!("the decorator writes a beehive");
        };
        assert!(
            (2..=3).contains(&bees.len()),
            "a nest carries {} occupants",
            bees.len()
        );
        for bee in bees {
            assert_eq!(bee.min_ticks_in_hive, BEE_MIN_TICKS_IN_HIVE);
            assert!((0..599).contains(&bee.ticks_in_hive));
        }
    }
    Ok(())
}

fn states_of(name: &str) -> Checked<std::ops::Range<u16>> {
    let entry = blocks()
        .0
        .block(name)
        .or_fault(format!("{name} is not a block"))?;
    let base = entry.base_state_id.number();
    Ok(base..base + entry.state_count)
}

#[test]
fn the_pale_garden_grows_pale_oaks_and_their_moss() {
    let (ctx, _) = tree_dimension(
        "minecraft:pale_garden",
        "minecraft:pale_garden_vegetation",
        4242,
    );
    let region = generate_area(
        &ctx.terrain,
        ctx.structures.as_deref(),
        &ctx.decoration,
        ColumnPos::new(-1, -1),
        ColumnPos::new(1, 1),
    )
    .expect("the area generates");
    let wanted = [
        "minecraft:pale_oak_log",
        "minecraft:pale_oak_leaves",
        "minecraft:pale_moss_block",
        "minecraft:pale_moss_carpet",
        "minecraft:short_grass",
        "minecraft:tall_grass",
    ]
    .map(|name| (name, states_of(name).expect("the corpus holds the block")));
    let mut counts = [0usize; 6];
    for merged in region.values() {
        for section in merged.sections.iter().flatten() {
            for index in 0..4096 {
                let cell = section
                    .0
                    .get_cell(index & 15, index >> 8, (index >> 4) & 15)
                    .unwrap();
                for (slot, (_, states)) in wanted.iter().enumerate() {
                    counts[slot] += usize::from(states.contains(&cell.0));
                }
            }
        }
    }
    for (count, (name, _)) in counts.iter().take(3).zip(&wanted) {
        assert!(*count > 0, "the pale garden placed no {name}: {counts:?}");
    }
    for (count, (name, _)) in counts.iter().skip(3).zip(wanted.iter().skip(3)) {
        assert!(
            *count > 0,
            "the moss patch's vegetation pass placed no {name}: {counts:?}"
        );
    }
}
