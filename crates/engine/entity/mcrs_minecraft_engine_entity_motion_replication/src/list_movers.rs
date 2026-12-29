use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::{Changed, Or, QueryFilter, With, Without};
use bevy_ecs::system::{Query, Res, ResMut};
use bevy_ecs::world::Ref;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_motion::{NoGravity, Still};
use mcrs_minecraft_engine_entity_motion_state::Movers;
use mcrs_minecraft_engine_tick::{TickState, tick_runs_normally};
use mcrs_minecraft_motion_state::OnGround;
use mcrs_minecraft_motion_state::{BodyRotation, Transform, Velocity};

type Unstepped<'w, 's, F> = Query<
    'w,
    's,
    (Entity, Ref<'static, Transform>),
    (
        F,
        Without<Player>,
        Or<(
            Changed<Transform>,
            Changed<Velocity>,
            Changed<OnGround>,
            Changed<BodyRotation>,
            Changed<NoGravity>,
        )>,
    ),
>;

pub(crate) fn list_still_movers(entities: Unstepped<With<Still>>, mut movers: ResMut<Movers>) {
    list_written(&entities, &mut movers);
}

pub(crate) fn list_frozen_movers(
    state: Option<Res<TickState>>,
    entities: Unstepped<Without<Still>>,
    mut movers: ResMut<Movers>,
) {
    if tick_runs_normally(state) {
        return;
    }
    list_written(&entities, &mut movers);
}

fn list_written<F: QueryFilter>(entities: &Unstepped<F>, movers: &mut Movers) {
    for (entity, transform) in entities {
        if !transform.is_added() {
            movers.push(entity);
        }
    }
}
