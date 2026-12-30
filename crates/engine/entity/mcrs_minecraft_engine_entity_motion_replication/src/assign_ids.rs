use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::query::{Has, With, Without};
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_engine_dimension::EntityIdCounter;
use mcrs_minecraft_engine_entity_motion::{Contacts, Kinematics};
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_motion_state::{BodyState, Rotation};
use mcrs_minecraft_replication::ReportedEntry;

use crate::Appearance;
use crate::network_ids::NetworkIds;
use crate::subject::Subject;
use mcrs_minecraft_engine_entity_motion_state::MotionId;

#[derive(Resource, Debug, Default)]
pub(crate) struct Newcomers(Vec<Entity>);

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

pub(crate) fn assign_id(
    add: On<Add<(Appearance, Contacts)>>,
    shown: Query<Has<MotionId>, (With<Appearance>, With<Contacts>, Without<Mob>)>,
    mut ids: ResMut<EntityIdCounter>,
    network_ids: Res<NetworkIds>,
    mut newcomers: ResMut<Newcomers>,
    mut commands: Commands,
) {
    let entity = add.event().entity;
    let Ok(numbered) = shown.get(entity) else {
        return;
    };
    if !numbered {
        let id = ids.allocate(|id| network_ids.is_live(id));
        commands.entity(entity).try_insert(MotionId(id));
    }
    newcomers.0.push(entity);
}

pub(crate) fn newcomers_waiting(newcomers: Res<Newcomers>) -> bool {
    !newcomers.0.is_empty()
}

pub(crate) fn release_newcomers(
    mut newcomers: ResMut<Newcomers>,
    entities: Query<(&MotionId, Kinematics), (With<Appearance>, Without<Mob>)>,
    mut assigned: ResMut<Assigned>,
) {
    for entity in newcomers.0.drain(..) {
        let Ok((id, kinematics)) = entities.get(entity) else {
            continue;
        };
        assigned.0.push(Release {
            subject: Subject { id: id.0, entity },
            state: kinematics.state(),
            look: kinematics.look(),
            head_yaw: kinematics
                .orientation()
                .map(|orientation| orientation.head_yaw),
            spawn_data: None,
            entries: Vec::new(),
        });
    }
}
