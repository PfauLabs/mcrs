use bevy::ecs::prelude::*;
use glam::DVec3;
use mcrs_minecraft_client_column_cache::{ColumnChange, ColumnStore};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{
    ClientEntity, DrawnAt, DrawnAtChanged, DrawnAtQuery, EntityFormChanged, EntityFormQuery,
    KindTicks, entity_size,
};
use mcrs_minecraft_entity_visual_frame::{EntityLight, HostLight};
use mcrs_minecraft_volume::LightVolume;
use mcrs_voxel::{BlockPos, ColumnPos};

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LightSampledAt(BlockPos);

fn eye_block(position: DVec3, eye_height: f32) -> BlockPos {
    let eye = (position + DVec3::Y * f64::from(eye_height))
        .floor()
        .as_ivec3();
    BlockPos::new(eye.x, eye.y, eye.z)
}

fn sample(columns: &ColumnStore, at: BlockPos) -> EntityLight {
    let Ok(light) = columns.light(at) else {
        return EntityLight::OPEN_SKY;
    };
    EntityLight {
        block: light >> 4,
        sky: light & 0x0f,
    }
}

pub(crate) fn write_entity_light(
    columns: Res<ColumnStore>,
    mut entities: Query<
        (
            Entity,
            &EntityType,
            DrawnAtQuery,
            EntityFormQuery,
            &KindTicks,
            Option<&mut LightSampledAt>,
            Option<&mut EntityLight>,
        ),
        (
            With<ClientEntity>,
            Without<HostLight>,
            Or<(
                DrawnAtChanged,
                EntityFormChanged,
                Changed<KindTicks>,
                Without<EntityLight>,
            )>,
        ),
    >,
    mut commands: Commands,
) {
    for (entity, &kind, drawn_at, form, ticks, sampled_at, light) in &mut entities {
        let at = eye_block(
            DrawnAt::from(drawn_at).0.translation,
            entity_size(kind, form.into(), ticks).eye_height,
        );
        match (sampled_at, light) {
            (Some(mut sampled_at), Some(mut light)) => {
                if sampled_at.0 != at {
                    sampled_at.0 = at;
                    light.set_if_neq(sample(&columns, at));
                }
            }
            _ => {
                commands
                    .entity(entity)
                    .insert((sample(&columns, at), LightSampledAt(at)));
            }
        }
    }
}

pub(crate) fn resample_relit_entities(
    columns: Res<ColumnStore>,
    mut changes: MessageReader<ColumnChange>,
    mut touched: Local<Vec<ColumnPos>>,
    mut entities: Query<(&LightSampledAt, &mut EntityLight), Without<HostLight>>,
) {
    touched.clear();
    touched.extend(changes.read().filter_map(|change| match change {
        ColumnChange::Arrived(pos, _)
        | ColumnChange::Departed(pos, _)
        | ColumnChange::Relit(pos, _) => Some(*pos),
        ColumnChange::Rebiomed(_)
        | ColumnChange::Filled(_)
        | ColumnChange::Reblocked(..)
        | ColumnChange::Signed(_) => None,
    }));
    if touched.is_empty() {
        return;
    }
    touched.sort_unstable();
    touched.dedup();
    for (sampled_at, mut light) in &mut entities {
        if touched
            .binary_search(&ColumnPos::from(sampled_at.0))
            .is_ok()
        {
            light.set_if_neq(sample(&columns, sampled_at.0));
        }
    }
}
