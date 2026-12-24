use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::query::{Has, With};
use bevy_ecs::system::{Commands, EntityCommands, If, Local, Query, Res, Single};
use glam::DVec3;
use mcrs_minecraft_collision_query::{EntityCollider, NoBodies, View, intersects};
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_table::BlockWorld;
use mcrs_minecraft_collision_world::QueryEntity;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_entity_data::EntryValue;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_mob::PhysicsTables;
use mcrs_minecraft_engine_projectile::{HitState, Projectile, ProjectileHit, Struck};
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::kind::Arrow;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_volume::BlockVolume;
use mcrs_voxel::{BlockPos, BlockStateId};

const STUCK_TICKS: u32 = 1200;
const HOLD_DISTANCE: f64 = 0.06;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(immutable)]
pub struct InGround(pub bool);

impl EntryValue for InGround {
    fn entry(&self) -> MetaDataValue<'static> {
        MetaDataValue::Boolean(self.0)
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stuck {
    block: BlockPos,
    state: BlockStateId,
    position: DVec3,
}

pub(crate) fn stick_in_block(
    hit: On<ProjectileHit>,
    mut arrows: Query<(&mut Projectile, &Body, Has<Stuck>), With<Arrow>>,
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    mut commands: Commands,
) {
    let Ok((mut projectile, body, was_stuck)) = arrows.get_mut(hit.entity) else {
        return;
    };
    let mut arrow = commands.entity(hit.entity);
    if was_stuck {
        leave_block(&mut arrow);
    }
    let (HitState::Open, Struck::Block { block, .. }) = (hit.state(), hit.struck) else {
        return;
    };
    let Some(state) = world
        .get(*dimension)
        .and_then(|view| view.block(block).ok())
    else {
        return;
    };
    projectile.live_for(STUCK_TICKS);
    let stuck = Stuck {
        block,
        state,
        position: body.state().position,
    };
    arrow.try_insert((InGround(true), stuck));
}

fn leave_block(arrow: &mut EntityCommands<'_>) {
    arrow.try_remove::<Stuck>().try_insert(InGround(false));
}

pub(crate) fn release_arrows(
    mut arrows: Query<(Entity, &EntityUuid, &Stuck, &Body, &mut Projectile)>,
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    tables: If<Res<PhysicsTables>>,
    mut colliders: Local<Vec<EntityCollider>>,
    mut commands: Commands,
) {
    let Some(view) = world.get(*dimension) else {
        return;
    };
    let solid = BlockWorld {
        blocks: &view,
        table: tables.collision(),
    };
    for (entity, &key, stuck, body, mut projectile) in &mut arrows {
        if !projectile.is_stopped() {
            leave_block(&mut commands.entity(entity));
            continue;
        }
        let position = body.state().position;
        let moved = position != stuck.position;
        if !moved && !matches!(view.block(stuck.block), Ok(state) if state != stuck.state) {
            continue;
        }
        let around = Aabb::new(position, position).inflate(DVec3::splat(HOLD_DISTANCE));
        let query = QueryEntity {
            key,
            position,
            fall_distance: 0.0,
            shift: false,
            powder_snow_solid: false,
            walks_on_powder_snow: false,
        };
        let held = View::new(&solid, &NoBodies, tables.tables());
        if !moved && intersects(held, &query, around, &mut colliders) {
            continue;
        }
        projectile.live_for(STUCK_TICKS);
        projectile.resume(DVec3::ZERO);
        leave_block(&mut commands.entity(entity));
    }
}
