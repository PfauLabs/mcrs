use bevy_ecs::prelude::*;
use bevy_ecs::system::{SystemParam, SystemParamItem};
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_session::ClientPhysicsTables;
use mcrs_minecraft_collision_table::BlockWorld;
use mcrs_minecraft_engine_entity_motion::{BlockPass, BlockSource};

#[derive(SystemParam)]
pub(crate) struct ViewerBlocks<'w> {
    columns: If<Res<'w, ColumnStore>>,
    tables: If<Res<'w, ClientPhysicsTables>>,
}

impl BlockSource for ViewerBlocks<'static> {
    fn lend(source: &SystemParamItem<'_, '_, Self>, pass: impl BlockPass) {
        let tables = source.tables.tables();
        pass.run(
            &BlockWorld {
                blocks: &**source.columns,
                table: &tables.collision,
            },
            tables,
        );
    }
}
