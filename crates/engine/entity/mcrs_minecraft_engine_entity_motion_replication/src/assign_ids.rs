use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::query::Without;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_engine_dimension::CellEntityIds;
use mcrs_minecraft_engine_entity_motion::{Body, Orientation};
use mcrs_minecraft_motion_state::{BodyState, OrientationState};
use mcrs_minecraft_replication::ReportedEntry;

use crate::Appearance;
use crate::SpawnOrder;
use crate::subject::Subject;
use mcrs_minecraft_engine_entity_motion_state::MotionId;

#[derive(Resource, Debug, Default)]
pub(crate) struct Assigned(pub(crate) Vec<Release>);

#[derive(Clone, Debug)]
pub(crate) struct Release {
    pub(crate) subject: Subject,
    pub(crate) body: BodyState,
    pub(crate) orientation: Option<OrientationState>,
    pub(crate) spawn_data: Option<i32>,
    pub(crate) entries: Vec<ReportedEntry>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Newcomer {
    order: Option<SpawnOrder>,
    index: usize,
    entity: Entity,
    body: BodyState,
    orientation: Option<OrientationState>,
}

pub(crate) fn assign_ids(
    mut commands: Commands,
    pending: Query<
        (Entity, &Body, Option<&Orientation>, Option<&SpawnOrder>),
        (With<Appearance>, Without<MotionId>),
    >,
    mut ids: ResMut<CellEntityIds>,
    mut assigned: ResMut<Assigned>,
    mut batch: Local<Vec<Newcomer>>,
) {
    batch.clear();
    for (index, (entity, body, orientation, order)) in pending.iter().enumerate() {
        batch.push(Newcomer {
            order: order.copied(),
            index,
            entity,
            body: *body.state(),
            orientation: orientation.map(|orientation| *orientation.state()),
        });
    }
    batch.sort_unstable_by_key(|newcomer| (newcomer.order, newcomer.index));
    for newcomer in &batch {
        let entity = newcomer.entity;
        let Some(id) = ids.allocate() else {
            tracing::warn!(?entity, "the cell has no entity id left; the entity waits");
            return;
        };
        commands
            .entity(entity)
            .try_insert(MotionId(id))
            .try_remove::<SpawnOrder>();
        assigned.0.push(Release {
            subject: Subject { id, entity },
            body: newcomer.body,
            orientation: newcomer.orientation,
            spawn_data: None,
            entries: Vec::new(),
        });
    }
}
