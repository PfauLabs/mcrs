use crate::fault::Checked;
use crate::fault::Fault;
use crate::fault::OrFault;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_codec::Holder;
use mcrs_minecraft_registry_fixtures::biome_registry;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_volume::VoxelStore;
use mcrs_minecraft_worldgen_corpus_fixtures::support::build_beta_router;
use mcrs_minecraft_worldgen_feature::placer::FeatureBuffers;
use mcrs_minecraft_worldgen_feature::proto::Feature;
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::build_program;
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::corpus_features;
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::one_step;
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::bare_fill_context;
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::flat_snapshot;
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::region_of;
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::with_program;
use mcrs_minecraft_worldgen_generator_fixtures::trees::dimension_over;
use mcrs_minecraft_worldgen_generator_fixtures::trees::tree_dimension;
use mcrs_minecraft_worldgen_generator_fixtures::trees::tree_tables;
use mcrs_minecraft_worldgen_seed_map::BiomeBuffers;
use mcrs_minecraft_worldgen_staging::{ColumnBlocks, ColumnRegion, RegionWrites};
use mcrs_minecraft_worldgen_terrain::dimension_layout;
use mcrs_voxel::BlockPos;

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

fn soil_tree(trunk: &str, decorators: &str) -> Checked<Feature> {
    Ok(serde_json::from_str(&format!(
        r#"{{
  "type": "minecraft:tree",
  "trunk_provider": {{ "id": "minecraft:oak_log", "properties": {{ "axis": "y" }} }},
  "trunk_placer": {{ {trunk}, "base_height": 4, "height_rand_a": 0, "height_rand_b": 0 }},
  "foliage_provider": {{ "id": "minecraft:oak_leaves",
      "properties": {{ "distance": "7", "persistent": "false", "waterlogged": "false" }} }},
  "foliage_placer": {{ "type": "minecraft:blob_foliage_placer", "height": 1, "offset": 0, "radius": 1 }},
  "minimum_size": {{ "type": "minecraft:two_layers_feature_size" }},
  "below_trunk_provider": "minecraft:soil_beneath_tree",
  "ignore_vines": true,
  "decorators": [{decorators}]
}}"#
    ))?)
}

const FLOOR_Y: i32 = 95;

#[derive(Debug, PartialEq)]
struct Ground {
    soil: usize,
    decorations: usize,
}

fn ground_below(feature: Holder<Feature>, floor: &str) -> Checked<Ground> {
    let height = serde_json::from_str(&format!(
        r#"{{"type":"minecraft:height_range","height":{{"absolute":{}}}}}"#,
        FLOOR_Y + 1
    ))?;
    let placed = Arc::new(CompiledPlacedFeature {
        id: Some(ResourceLocationBuf::read("minecraft:soil_tree")?),
        placed: PlacedFeature {
            feature,
            placement: vec![height],
        },
    });
    let terrain = Arc::new(build_beta_router()?);
    let layout = dimension_layout(&terrain.router, -64, 24).or_fault("a column extent")?;
    let registry = biome_registry(&["minecraft:plains"])?;
    let program = build_program(
        &one_step(vec![placed], "minecraft:plains"),
        corpus_features(),
        &registry,
        0,
    );
    let ctx = bare_fill_context(terrain);
    let decoration = with_program(&ctx, Arc::new(program));

    let state = |name: &str| -> Checked<VoxelId> {
        let state = blocks().0.default_state(name).or_fault("a block")?;
        Ok(VoxelId::from(state.number()))
    };
    let floor = state(floor)?;
    let soil = [state("minecraft:dirt")?, state("minecraft:rooted_dirt")?];
    let gold = state("minecraft:gold_block")?;

    let center = ColumnPos::new(3, -5);
    let snapshots = region_of(center, |col| {
        flat_snapshot(
            col,
            layout,
            |section_y| (section_y * 16 <= FLOOR_Y).then_some(floor),
            Some(FLOOR_Y + 1),
        )
    });
    let mut column = ColumnBlocks::new(layout);
    column.unpack(&snapshots[4].sections);
    let mut writes = RegionWrites::default();
    let mut biome = BiomeBuffers::default();
    let inputs = ctx.terrain.region_inputs();
    let mut region = ColumnRegion::new(
        &snapshots,
        &mut column,
        &inputs,
        &decoration.support,
        &mut writes,
        &mut biome,
    );
    decoration.run(&mut region, 0, &[], &mut FeatureBuffers::default());

    let count = |y: i32, wanted: &[VoxelId]| {
        (-10..=10)
            .flat_map(|x| {
                (-10..=10).map(move |z| BlockPos::new(center.x * 16 + x, y, center.z * 16 + z))
            })
            .filter(|&at| wanted.contains(&VoxelId(region.voxel(at).number())))
            .count()
    };
    let ground = Ground {
        soil: count(FLOOR_Y, &soil),
        decorations: count(FLOOR_Y + 1, &[gold]),
    };
    if region.finish().is_empty() {
        return Err(Fault::new("the tree did not grow"));
    }
    Ok(ground)
}

#[test]
fn a_tree_on_grass_takes_the_soil_of_its_trunk_placer_and_decorates_around_it() -> Checked {
    const STRAIGHT: &str = r#""type": "minecraft:straight_trunk_placer""#;
    const PLACE_ON_GROUND: &str = r#"{ "type": "minecraft:place_on_ground",
        "block_state_provider": { "id": "minecraft:gold_block" },
        "height": 0, "radius": 4, "tries": 500 }"#;

    let shipped = |id: &str| -> Checked<Holder<Feature>> {
        let feature = corpus_features()
            .features
            .get(&ResourceLocationBuf::read(id)?)
            .or_fault(format!("{id} is shipped"))?;
        Ok(Holder::Inline(Box::new(feature.clone())))
    };
    let inline = |trunk: &str, decorators: &str| -> Checked<Holder<Feature>> {
        Ok(Holder::Inline(Box::new(soil_tree(trunk, decorators)?)))
    };
    let mut cases = Vec::new();
    for (soil, ids) in [
        (
            1,
            &[
                "minecraft:oak",
                "minecraft:fancy_oak",
                "minecraft:acacia",
                "minecraft:cherry",
                "minecraft:orange_poplar",
                "minecraft:azalea_tree",
            ][..],
        ),
        (4, &["minecraft:dark_oak", "minecraft:mega_jungle_tree"][..]),
        (0, &["minecraft:mangrove"][..]),
    ] {
        for &id in ids {
            cases.push((id, shipped(id)?, "minecraft:grass_block", soil, 0));
        }
    }
    let wide = format!(r#"{STRAIGHT}, "trunk_width": 2"#);
    cases.extend([
        ("wide", inline(&wide, "")?, "minecraft:grass_block", 4, 0),
        (
            "giant",
            inline(r#""type": "minecraft:giant_trunk_placer""#, "")?,
            "minecraft:grass_block",
            4,
            0,
        ),
        (
            "ground on grass",
            inline(STRAIGHT, PLACE_ON_GROUND)?,
            "minecraft:grass_block",
            1,
            80,
        ),
        (
            "ground on podzol",
            inline(STRAIGHT, PLACE_ON_GROUND)?,
            "minecraft:podzol",
            0,
            0,
        ),
    ]);

    let mut got = Vec::new();
    let mut wanted = Vec::new();
    for (case, feature, floor, soil, decorations) in cases {
        let ground = ground_below(feature, floor)
            .map_err(|error| Fault::new(format!("{case}: {error:?}")))?;
        got.push((case, ground));
        wanted.push((case, Ground { soil, decorations }));
    }
    assert_eq!(got, wanted);
    Ok(())
}
