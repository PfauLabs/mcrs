use bevy_ecs::prelude::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Query;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_damage::Vitals;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_player_state::PlayerBody;
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_mob_ai::PlayerFlags;
use mcrs_minecraft_mob_ai::PlayerRow;
use mcrs_minecraft_mob_ai::PlayerTable;

pub(crate) type Players<'w, 's> = Query<
    'w,
    's,
    (
        &'static Owner,
        &'static EntityUuid,
        &'static Transform,
        Option<&'static PlayerGameMode>,
        Option<&'static Vitals>,
        PlayerBody,
    ),
    With<Player>,
>;

#[derive(Resource, Debug, Default)]
pub(crate) struct BrainPlayers(pub(crate) PlayerTable);

pub(crate) fn rebuild_players(players: Players, mut table: ResMut<BrainPlayers>) {
    table.0.rebuild(
        players
            .iter()
            .map(|(owner, uuid, transform, mode, vitals, body)| {
                let spectator = mode.is_some_and(|mode| mode.0 == GameMode::Spectator);
                let alive = if vitals.is_none_or(Vitals::has_health) {
                    PlayerFlags::ALIVE
                } else {
                    PlayerFlags::NONE
                };
                PlayerRow {
                    player: EntityId(u64::from(player_network_id(owner.0).cast_unsigned())),
                    key: *uuid,
                    position: transform.translation,
                    eye_height: body.dimensions().eye_height,
                    flags: if spectator {
                        alive.union(PlayerFlags::SPECTATOR)
                    } else {
                        alive
                    },
                    visibility: 1.0,
                    vehicle: None,
                }
            }),
    );
}
