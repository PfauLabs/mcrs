use bevy_ecs::entity::Entity;
use bevy_ecs::query::QueryFilter;
use bevy_ecs::query::Without;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_engine_dimension::{EntityIdCounter, EntityIndex};
use mcrs_minecraft_engine_entity_motion::{Body, Orientation};
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_motion_state::{BodyState, OrientationState};
use mcrs_minecraft_replication::ReportedEntry;

use crate::SpawnOrder;
use crate::network_ids::NetworkIds;
use crate::publish_motion::KindValues;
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
    uuid: EntityUuid,
    entity: Entity,
    body: BodyState,
    orientation: Option<OrientationState>,
}

pub(crate) fn assign_ids<F: QueryFilter + 'static>(
    mut commands: Commands,
    pending: Query<
        (
            Entity,
            Option<&EntityUuid>,
            Option<&Body>,
            Option<KindValues>,
            Option<&Orientation>,
            Option<&SpawnOrder>,
        ),
        (F, Without<MotionId>),
    >,
    mut ids: ResMut<EntityIdCounter>,
    network_ids: Res<NetworkIds>,
    index: Res<EntityIndex>,
    mut assigned: Option<ResMut<Assigned>>,
    mut batch: Local<Vec<Newcomer>>,
) {
    batch.clear();
    for (entity, uuid, body, kind, orientation, order) in &pending {
        let (Some(&uuid), Some(body), Some(_)) = (
            uuid.filter(|uuid| index.get(**uuid) == Some(entity)),
            body,
            kind,
        ) else {
            tracing::warn!(
                %entity,
                ?uuid,
                "an entity lacks a UUID of its own, a body or a kind; the spawn is refused"
            );
            commands.entity(entity).try_despawn();
            continue;
        };
        batch.push(Newcomer {
            order: order.copied(),
            uuid,
            entity,
            body: *body.state(),
            orientation: orientation.map(|orientation| *orientation.state()),
        });
    }
    batch.sort_unstable_by_key(|newcomer| (newcomer.order, newcomer.uuid, newcomer.entity));
    for newcomer in &batch {
        let entity = newcomer.entity;
        let id = ids.allocate(|id| network_ids.is_live(id));
        commands
            .entity(entity)
            .try_insert(MotionId(id))
            .try_remove::<SpawnOrder>();
        if let Some(assigned) = &mut assigned {
            assigned.0.push(Release {
                subject: Subject { id, entity },
                body: newcomer.body,
                orientation: newcomer.orientation,
                spawn_data: None,
                entries: Vec::new(),
            });
        }
    }
}
