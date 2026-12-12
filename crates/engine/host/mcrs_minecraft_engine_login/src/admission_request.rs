use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::system::Commands;
use mcrs_minecraft_engine_shared::GameProfile;

#[derive(Component, Debug)]
pub struct AwaitingAdmission(pub GameProfile);

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoginGate {
    #[event_target]
    pub connection: Entity,
}

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AdmissionDue {
    #[event_target]
    pub(crate) connection: Entity,
}

pub(crate) fn request_admission(mut commands: Commands, connection: Entity, profile: GameProfile) {
    commands
        .entity(connection)
        .insert(AwaitingAdmission(profile));
    commands.trigger(LoginGate { connection });
    commands.trigger(AdmissionDue { connection });
}
