use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::query::Without;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_engine_dimension::EntityIdCounter;
use mcrs_minecraft_engine_entity::Rotation;
use mcrs_minecraft_engine_entity_motion::Kinematics;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_replication::ReportedEntry;

use crate::Appearance;
use crate::SpawnOrder;
use crate::network_ids::NetworkIds;
use crate::subject::Subject;
use mcrs_minecraft_engine_entity_motion_state::MotionId;

#[derive(Resource, Debug, Default)]
pub(crate) struct Assigned(pub(crate) Vec<Release>);

#[derive(Clone, Debug)]
pub(crate) struct Release {
    pub(crate) subject: Subject,
    pub(crate) state: BodyState,
    pub(crate) look: Rotation,
    pub(crate) head_yaw: Option<f32>,
    pub(crate) spawn_data: Option<i32>,
    pub(crate) entries: Vec<ReportedEntry>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Newcomer {
    order: Option<SpawnOrder>,
    index: usize,
    entity: Entity,
    state: BodyState,
    look: Rotation,
    head_yaw: Option<f32>,
}

pub(crate) fn assign_ids(
    mut commands: Commands,
    pending: Query<
        (Entity, Kinematics, Option<&SpawnOrder>),
        (With<Appearance>, Without<MotionId>),
    >,
    mut ids: ResMut<EntityIdCounter>,
    network_ids: Res<NetworkIds>,
    mut assigned: ResMut<Assigned>,
    mut batch: Local<Vec<Newcomer>>,
) {
    batch.clear();
    for (index, (entity, kinematics, order)) in pending.iter().enumerate() {
        batch.push(Newcomer {
            order: order.copied(),
            index,
            entity,
            state: kinematics.state(),
            look: kinematics.look(),
            head_yaw: kinematics
                .orientation()
                .map(|orientation| orientation.head_yaw),
        });
    }
    batch.sort_unstable_by_key(|newcomer| (newcomer.order, newcomer.index));
    for newcomer in &batch {
        let entity = newcomer.entity;
        let id = ids.allocate(|id| network_ids.is_live(id));
        commands
            .entity(entity)
            .try_insert(MotionId(id))
            .try_remove::<SpawnOrder>();
        assigned.0.push(Release {
            subject: Subject { id, entity },
            state: newcomer.state,
            look: newcomer.look,
            head_yaw: newcomer.head_yaw,
            spawn_data: None,
            entries: Vec::new(),
        });
    }
}
