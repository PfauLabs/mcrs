use bevy_ecs::prelude::*;
use bevy_ecs::system::{SystemParam, SystemParamItem};
use glam::DVec3;
use mcrs_minecraft_client_column_cache::{ColumnChange, ColumnStore};
use mcrs_minecraft_client_session::ClientPhysicsTables;
use mcrs_minecraft_collision_table::BlockWorld;
use mcrs_minecraft_engine_entity_motion::StirredTiles;
use mcrs_minecraft_engine_entity_motion::{BlockPass, BlockSource};
use mcrs_minecraft_entity_key::TileKey;

pub(crate) fn tiles_stirred(stirred: Res<StirredTiles>) -> bool {
    !stirred.is_empty()
}

pub(crate) fn stir_changed_blocks(
    mut changes: MessageReader<ColumnChange>,
    mut stirred: ResMut<StirredTiles>,
) {
    let tiles = changes.read().filter_map(|change| match change {
        ColumnChange::Reblocked(at, _) => Some(TileKey::at(at.as_dvec3())),
        ColumnChange::Arrived(column, _) => {
            let corner = column.min_block(0);
            Some(TileKey::at(DVec3::new(
                f64::from(corner.x),
                0.0,
                f64::from(corner.z),
            )))
        }
        _ => None,
    });
    stirred.replace(tiles);
}

#[derive(SystemParam)]
pub(crate) struct ViewerBlocks<'w> {
    columns: Option<Res<'w, ColumnStore>>,
    tables: Option<Res<'w, ClientPhysicsTables>>,
}

impl BlockSource for ViewerBlocks<'static> {
    fn lend(source: &SystemParamItem<'_, '_, Self>, pass: impl BlockPass) {
        let (Some(columns), Some(tables)) = (&source.columns, &source.tables) else {
            return;
        };
        let tables = tables.tables();
        pass.run(
            &BlockWorld {
                blocks: &**columns,
                table: &tables.collision,
            },
            tables,
        );
    }
}
