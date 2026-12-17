use bevy_app::AppExit;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::system::Query;
use bevy_ecs::world::World;
use mcrs_engine_link::{Link, Placement};
use mcrs_minecraft_anvil::{ChunkStructures, ColumnTicks, StoredColumn, StoredSection};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_chunk::ChunkBlocks;
use mcrs_minecraft_engine_columns::BlockHeightmapPredicates;
use mcrs_minecraft_engine_generation::{
    ColumnAnswers, ColumnRequests, claim_generation, stored_column,
};
use mcrs_minecraft_engine_section::section_states;
use mcrs_minecraft_engine_world::DimensionBuild;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_flat::FlatColumn;
use mcrs_voxel::SectionPos;
use tracing::error;

use crate::flat_plans::FlatPlans;
use crate::flat_stage::FlatStage;

#[derive(Component)]
pub(crate) struct FlatGeneration {
    link: Link<FlatStage>,
}

pub(crate) fn claim_flat_dimension(
    host: &mut World,
    label: Entity,
    build: &DimensionBuild<'_>,
    _cell: &World,
) {
    let dimension = build.dimension.location();
    let Some(settings) = host
        .get_resource::<FlatPlans>()
        .and_then(|plans| plans.0.get(dimension))
    else {
        return;
    };
    let first = build.type_config.min_y >> SectionPos::BITS;
    let Some(layout) = ColumnLayout::new(first, build.type_config.section_count) else {
        error!(%dimension, "the dimension type gives no column extent");
        return;
    };
    let column = host
        .get_resource::<BlockHeightmapPredicates>()
        .zip(host.get_resource::<Blocks>())
        .map(|(predicates, blocks)| {
            let flat = FlatColumn::build(settings, layout, &predicates.0);
            stored_flat_column(first, flat, blocks.state_count())
        });
    let Some(column) = column else {
        error!(%dimension, "no heightmap predicates or blocks for this flat dimension");
        return;
    };
    let Ok(mut entity) = host.get_entity_mut(label) else {
        return;
    };
    if let Err(claimed) = claim_generation(&mut entity) {
        error!(%dimension, "{claimed}");
        host.write_message(AppExit::error());
        return;
    }
    entity.insert(FlatGeneration {
        link: Link::new(FlatStage::new(column), Placement::Inline),
    });
}

fn stored_flat_column(first: i32, flat: FlatColumn, states: usize) -> StoredColumn {
    let sections = flat
        .sections
        .into_iter()
        .flatten()
        .map(|(blocks, biomes)| {
            StoredSection::new(
                ChunkBlocks::new(section_states(&blocks, states)),
                biomes,
                None,
                None,
            )
        })
        .collect();
    stored_column(
        first,
        sections,
        flat.heightmaps,
        Vec::new(),
        ChunkStructures::default(),
        ColumnTicks::default(),
    )
}

pub(crate) fn request_flat_columns(
    mut generation: Query<(&mut FlatGeneration, &mut ColumnRequests)>,
) {
    for (mut generation, mut requests) in &mut generation {
        for want in requests.take_wanted() {
            generation.link.send(want.column);
        }
    }
}

pub(crate) fn collect_flat_columns(
    mut generation: Query<(&mut FlatGeneration, &mut ColumnAnswers)>,
) {
    for (mut generation, mut answers) in &mut generation {
        answers.extend(generation.link.outputs());
    }
}
