use bevy_ecs::prelude::*;
use bevy_ecs::system::{SystemParam, SystemParamItem};
use glam::DVec3;
use mcrs_minecraft_client_column_cache::{ColumnChange, ColumnStore};
use mcrs_minecraft_client_session::ClientPhysicsTables;
use mcrs_minecraft_collision_table::BlockWorld;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion::StirredTiles;
use mcrs_minecraft_engine_entity_motion::{BlockPass, BlockSource};
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_entity_motion_state::ticked;
use mcrs_minecraft_entity_key::TileKey;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::ClientEntity;
use mcrs_minecraft_motion_state::Age;

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::marker_toggle,
        reason = "the motion engine defines `MotionHold` as the marker that keeps an entity out of its step query"
    )
)]
pub(crate) fn hold_entities_that_do_not_step(
    mut commands: Commands,
    entities: Populated<(Entity, &ClientEntity, Ref<Age>, Has<MotionHold>), With<Body>>,
) {
    for (entity, client, age, held) in &entities {
        let first_orb_tick = client.kind == EntityType::ExperienceOrb && age.get() == 1;
        let steps = ticked(&age) && !first_orb_tick;
        match (steps, held) {
            (true, true) => {
                commands.entity(entity).remove::<MotionHold>();
            }
            (false, false) => {
                commands.entity(entity).insert(MotionHold);
            }
            _ => {}
        }
    }
}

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
    columns: Res<'w, ColumnStore>,
    tables: Res<'w, ClientPhysicsTables>,
}

impl BlockSource for ViewerBlocks<'static> {
    fn lend(source: &SystemParamItem<'_, '_, Self>, pass: impl BlockPass) {
        let tables = source.tables.tables();
        pass.run(
            &BlockWorld {
                blocks: &*source.columns,
                table: &tables.collision,
            },
            tables,
        );
    }
}
