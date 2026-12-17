use bevy::prelude::*;
use mcrs_minecraft_chunk::PalettedContainer;
use mcrs_minecraft_client_column::{AIR, Column, Section};
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_session::ClientPhysicsTables;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_physics_fixtures::TestBlocks;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_voxel::{ColumnPos, LocalPos};
use std::iter;

pub const FLOOR_TOP: f64 = 16.0;

pub fn stone_floor(app: &mut App, extent: ColumnLayout) {
    let blocks = TestBlocks::new();
    let ground = Section {
        blocks: Box::new([blocks.stone; LocalPos::COUNT]),
        biomes: PalettedContainer::Homogeneous(0),
        states: vec![AIR, blocks.stone],
    };
    let mut columns = ColumnStore::default();
    columns.enter(extent);
    columns.insert(
        ColumnPos::new(0, 0),
        Column::unlit(
            extent.min_section_y(),
            iter::once(Some(ground))
                .chain(iter::repeat_with(|| None))
                .take(extent.sections().get() as usize)
                .collect(),
        ),
    );
    app.insert_resource(columns)
        .insert_resource(ClientPhysicsTables::new(Tables::new(blocks.table)));
}
