use bevy_app::{App, Plugin};
use bevy_ecs::prelude::*;
use mcrs_minecraft_core::{Difficulty, DifficultyEdit};
use mcrs_minecraft_engine_channel::edit_server;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_shared::{GameProfile, PlayerOpLevel, ServerEdit, WorldHost};
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundChangeDifficulty, ServerboundLockDifficulty,
};

#[derive(Clone)]
pub(crate) struct DifficultyRequestsPlugin;

impl Plugin for DifficultyRequestsPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(request_difficulty)
            .add_observer(request_lock);
    }
}

type Requesters<'w, 's> =
    Query<'w, 's, (&'static PlayerOpLevel, &'static GameProfile), With<Owner>>;

fn request_difficulty(
    event: On<Received<ServerboundChangeDifficulty>>,
    players: Requesters,
    owner: Option<Res<WorldHost>>,
    commands: Commands,
) {
    if let Some(difficulty) = event
        .packet()
        .and_then(|packet| Difficulty::from_id(packet.difficulty.0))
    {
        queue_request(
            event.entity,
            DifficultyEdit::Request(difficulty),
            &players,
            owner.as_deref(),
            commands,
        );
    }
}

fn request_lock(
    event: On<Received<ServerboundLockDifficulty>>,
    players: Requesters,
    owner: Option<Res<WorldHost>>,
    commands: Commands,
) {
    if let Some(packet) = event.packet() {
        let edit = if packet.locked {
            DifficultyEdit::Lock
        } else {
            DifficultyEdit::Unlock
        };
        queue_request(event.entity, edit, &players, owner.as_deref(), commands);
    }
}

fn queue_request(
    player: Entity,
    edit: DifficultyEdit,
    players: &Requesters,
    owner: Option<&WorldHost>,
    mut commands: Commands,
) {
    let Ok((&op_level, profile)) = players.get(player) else {
        return;
    };
    let permitted = op_level.clamped() >= PlayerOpLevel::GAMEMASTERS
        || owner.is_some_and(|owner| owner.id == profile.id);
    if permitted {
        let edit = ServerEdit::Difficulty(edit);
        commands.queue(move |world: &mut World| edit_server(world, edit));
    } else {
        tracing::debug!(player = %profile.username, ?edit, "a difficulty request without permission is ignored");
    }
}
