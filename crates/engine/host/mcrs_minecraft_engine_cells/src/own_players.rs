use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Populated, Res, ResMut};
use mcrs_minecraft_engine_dimension::DimensionLabel;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_pose::Dimensions;

use mcrs_minecraft_engine_health::Health;
use mcrs_minecraft_engine_player_state::PlayerShape;

pub(crate) struct OwnRow {
    pub(crate) dim: Entity,
    pub(crate) session: PlayerSession,
    pub(crate) transform: Transform,
    pub(crate) mode: GameMode,
    pub(crate) dimensions: Dimensions,
    pub(crate) has_health: bool,
}

#[derive(Resource, Default)]
pub(crate) struct OwnPlayers(pub(crate) Vec<OwnRow>);

type RosterQuery<'w, 's> = Populated<
    'w,
    's,
    (
        &'static Owner,
        &'static Transform,
        &'static PlayerGameMode,
        PlayerShape,
        Option<&'static Health>,
    ),
    With<Player>,
>;

pub(crate) fn report_own_players(
    label: Res<DimensionLabel>,
    players: RosterQuery,
    mut own: ResMut<OwnPlayers>,
) {
    own.0.clear();
    own.0.extend(
        players
            .iter()
            .map(|(&Owner(session), &transform, mode, body, health)| OwnRow {
                dim: label.0,
                session,
                transform,
                mode: mode.0,
                dimensions: body.dimensions(),
                has_health: health.is_none_or(Health::has_health),
            }),
    );
}
