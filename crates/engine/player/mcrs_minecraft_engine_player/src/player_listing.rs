use crate::replicated::Replicated;
use bevy_ecs::lifecycle::{Add, Insert};
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Query, Res, ResMut, With};
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_player_state::ListedGameMode;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_shared::{GameProfile, HiddenBy, TileEvents};
use mcrs_minecraft_engine_tab_list::{
    OutboundTabPlayer, TabLookParts, TabPlayerChanges, ViewsList,
};
use mcrs_minecraft_replication::{Listing, PlayerData, PlayerProfile};

pub(crate) fn note_added_player(add: On<Add<Player>>, mut changes: ResMut<TabPlayerChanges>) {
    changes.note(add.entity);
}

pub(crate) fn note_changed_reasons(
    insert: On<Insert<HiddenBy>>,
    players: Query<(&HiddenBy, Option<&Replicated>), With<Player>>,
    mut changes: ResMut<TabPlayerChanges>,
) {
    if let Ok((hidden_by, replicated)) = players.get(insert.entity)
        && replicated.is_none_or(|replicated| replicated.listing != listing(Some(hidden_by)))
    {
        changes.note(insert.entity);
    }
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
pub(crate) fn tab_players_changed(changes: Res<TabPlayerChanges>) -> bool {
    !changes.is_empty()
}

pub(crate) fn report_tab_players(
    mut changes: ResMut<TabPlayerChanges>,
    mut players: Query<
        (
            &Owner,
            Option<&ListedGameMode>,
            Option<&HiddenBy>,
            TabLookParts,
            Option<&ViewsList>,
            Option<&GameProfile>,
            Option<&mut Replicated>,
        ),
        With<Player>,
    >,
    mut reports: MessageWriter<OutboundTabPlayer>,
    mut events: ResMut<TileEvents>,
) {
    for player in changes.drain() {
        let Ok((&Owner(session), game_mode, hidden_by, look, views, profile, replicated)) =
            players.get_mut(player)
        else {
            continue;
        };
        let listing = listing(hidden_by);
        reports.write(OutboundTabPlayer {
            session,
            game_mode: game_mode.copied().unwrap_or_default().0,
            listing,
            look: look.look(),
            views: views.map(|views| views.0),
        });
        if let Some(mut replicated) = replicated
            && replicated.listing != listing
        {
            events.push(
                replicated.tile,
                replicated.id,
                EntityEvent::Data(PlayerData::SpawnProfile(spawn_profile(listing, profile)).into()),
            );
            replicated.listing = listing;
        }
    }
}

pub(crate) fn listing(hidden_by: Option<&HiddenBy>) -> Listing {
    if hidden_by.is_some_and(HiddenBy::hides_row) {
        Listing::Unlisted
    } else {
        Listing::Listed
    }
}

pub(crate) fn spawn_profile(
    listing: Listing,
    profile: Option<&GameProfile>,
) -> Option<PlayerProfile> {
    match listing {
        Listing::Listed => None,
        Listing::Unlisted => profile.map(|profile| PlayerProfile {
            username: profile.username.clone(),
            properties: profile.properties.clone(),
        }),
    }
}
