use bevy_ecs::prelude::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Populated, Res, ResMut};
use mcrs_minecraft_engine_dimension::DimensionLabel;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_game_mode::PlayerGameMode;

use mcrs_minecraft_damage::Vitals;
use mcrs_minecraft_engine_channel::RosterRow;
use mcrs_minecraft_engine_player_state::{PlayerBody, PlayerFileState};
use mcrs_minecraft_engine_shared::GameProfile;

#[derive(Resource, Default)]
pub(crate) struct OwnPlayers(pub(crate) Vec<RosterRow>);

type RosterQuery<'w, 's> = Populated<
    'w,
    's,
    (
        &'static Owner,
        &'static GameProfile,
        &'static Transform,
        &'static PlayerGameMode,
        PlayerBody,
        Option<&'static Vitals>,
        Option<&'static PlayerFileState>,
    ),
    With<Player>,
>;

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the roster moves to the coordinator by value on each tick, and the profile keeps the name as a `String`, so each row clones it"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(1))]
pub(crate) fn report_own_players(
    label: Res<DimensionLabel>,
    players: RosterQuery,
    mut own: ResMut<OwnPlayers>,
) {
    own.0.clear();
    own.0.extend(players.iter().map(
        |(&Owner(session), profile, &transform, mode, body, vitals, file_state)| RosterRow {
            dim: label.0,
            session,
            uuid: profile.id,
            name: profile.username.clone(),
            transform,
            mode: mode.0,
            dimensions: body.dimensions(),
            has_health: vitals.is_none_or(Vitals::has_health),
            experience_level: file_state.map_or(0, |s| s.xp_level),
            experience_points: file_state.map_or(0, PlayerFileState::xp_points_in_level),
        },
    ));
}
