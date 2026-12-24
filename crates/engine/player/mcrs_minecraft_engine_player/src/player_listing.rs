use crate::replicated::Replicated;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::{Add, Insert};
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Query, Res, ResMut, Resource, With};
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_shared::{GameProfile, HiddenBy, OutboundListing, TileEvents};
use mcrs_minecraft_replication::{Listing, PlayerData, PlayerProfile};

#[derive(Resource, Debug, Default)]
pub(crate) struct ListingChanges(Vec<Entity>);

pub(crate) fn note_added_player(add: On<Add<Player>>, mut changes: ResMut<ListingChanges>) {
    changes.0.push(add.entity);
}

pub(crate) fn note_changed_reasons(
    insert: On<Insert<HiddenBy>>,
    players: Query<(&HiddenBy, Option<&Replicated>), With<Player>>,
    mut changes: ResMut<ListingChanges>,
) {
    if let Ok((hidden_by, replicated)) = players.get(insert.entity)
        && replicated.is_none_or(|replicated| replicated.listing != listing(Some(hidden_by)))
    {
        changes.0.push(insert.entity);
    }
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
pub(crate) fn listing_changed(changes: Res<ListingChanges>) -> bool {
    !changes.0.is_empty()
}

pub(crate) fn report_listings(
    mut changes: ResMut<ListingChanges>,
    mut players: Query<
        (
            &Owner,
            Option<&HiddenBy>,
            Option<&GameProfile>,
            Option<&mut Replicated>,
        ),
        With<Player>,
    >,
    mut listings: MessageWriter<OutboundListing>,
    mut events: ResMut<TileEvents>,
) {
    changes.0.sort_unstable();
    changes.0.dedup();
    for player in changes.0.drain(..) {
        let Ok((&Owner(session), hidden_by, profile, replicated)) = players.get_mut(player) else {
            continue;
        };
        let listing = listing(hidden_by);
        listings.write(OutboundListing { session, listing });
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
