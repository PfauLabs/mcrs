use crate::air_section;
use bevy::prelude::*;
use mcrs_minecraft_client_column::{AIR, Column, Section, StoredBlocks};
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
    let ground = StoredBlocks {
        cells: Box::new([blocks.stone; LocalPos::COUNT]),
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
                .map(|blocks| Section {
                    blocks,
                    ..air_section(0)
                })
                .collect(),
        ),
    );
    app.insert_resource(columns)
        .insert_resource(ClientPhysicsTables::new(Tables::new(blocks.table)));
}
