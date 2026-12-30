use crate::fault::Checked;
use crate::fault::OrFault;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_generator_fixtures::trees::dimension_over;
use mcrs_minecraft_worldgen_generator_fixtures::trees::tree_dimension;
use mcrs_minecraft_worldgen_generator_fixtures::trees::tree_tables;

use mcrs_minecraft_resource::TagKeyBuf;

use std::sync::Arc;

use fixedbitset::FixedBitSet;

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
    use mcrs_minecraft_block_entity::{BEE_MIN_TICKS_IN_HIVE, TypedBlockEntity};

    let (ctx, _) = dimension_over("minecraft:plains", Arc::new(bee_tables()?), 4242);

    let region = generate_area(
        &ctx.terrain,
        &ctx.structures,
        &ctx.decoration,
        ColumnPos::new(-1, -1),
        ColumnPos::new(1, 1),
    )?;
    let nests: Vec<TypedBlockEntity> = region
        .values()
        .flat_map(|merged| merged.block_entities.iter())
        .map(|entity| TypedBlockEntity::from_compound(entity.saved()).unwrap())
        .collect();
    assert!(
        !nests.is_empty(),
        "nine columns of a tree whose beehive always fires produced no nest"
    );
    for nest in &nests {
        let TypedBlockEntity::Beehive { bees, .. } = nest else {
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
        &ctx.structures,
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
