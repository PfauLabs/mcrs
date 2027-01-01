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
use mcrs_minecraft_engine_entity_motion::{Contacts, Kinematics, KinematicsItem};
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_entity_tick::TickOutcome;
use mcrs_minecraft_replication::{MobState, ReportedEntry};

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
    pub(crate) view: MobState,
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
            view: viewed(&kinematics, &TickOutcome::default()),
            spawn_data: None,
            entries: Vec::new(),
        });
    }
}

pub(crate) fn viewed(kinematics: &KinematicsItem, outcome: &TickOutcome) -> MobState {
    let state = kinematics.state();
    let look = kinematics.look();
    let mut view = MobState {
        position: state.position,
        velocity: state.velocity,
        on_ground: state.flags.on_ground,
        horizontal_collision: state.flags.horizontal_collision,
        vertical_collision: state.flags.vertical_collision,
        bounced: outcome.bounced,
        yaw: look.yaw(),
        pitch: look.pitch(),
        ..MobState::default()
    };
    if let Some(orientation) = kinematics.orientation() {
        view.head_yaw = orientation.head_yaw;
    }
    view
}
