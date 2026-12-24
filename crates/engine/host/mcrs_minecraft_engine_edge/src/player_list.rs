use bevy_app::{App, Plugin, Update};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Changed, Commands, Component, Local, Populated, Query, Res, ResMut};
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::world::{Mut, World};
use mcrs_minecraft_engine_bridge::{Latency, SessionConnection};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget, to, to_target};
use mcrs_minecraft_engine_connection::server_side_connection_event::Leave;
use mcrs_minecraft_engine_host::HostNoticeSystems;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_session::{PlayerSession, SessionAnchors};
use mcrs_minecraft_engine_shared::{GameProfile, OutboundGameMode, OutboundListing};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::configuration::ServerboundClientInformation as ConfigurationInformation;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::player_list::PlayerListEntry;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundClientInformation as GameInformation;
use mcrs_minecraft_replication::Listing;
use mcrs_minecraft_replication_codec::{
    ListedProfile, ListedState, entry_packet, game_mode_packet, hat_packet, join_packets,
    latency_entry, latency_packet, remove_packet, unlisted_packet,
};
use smallvec::SmallVec;

const LATENCY_PERIOD_TICKS: u32 = 600;

pub struct PlayerListPlugin;

impl Plugin for PlayerListPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlayerList>();
        app.add_observer(leave);
        app.add_observer(configure_hat);
        app.add_observer(play_hat);
        app.add_systems(
            Update,
            (send_hats, send_latency.run_if(latency_due))
                .chain()
                .in_set(HostNoticeSystems::PlayerList),
        );
    }
}

#[derive(Resource, Debug, Default)]
pub(crate) struct PlayerList {
    entries: Vec<Entry>,
    departed: Vec<Uuid>,
}

#[derive(Debug)]
struct Entry {
    session: PlayerSession,
    connection: Entity,
    uuid: Uuid,
    profile: ListedProfile,
    game_mode: GameMode,
    hat: bool,
    listing: Listing,
}

impl Entry {
    fn is_listed(&self) -> bool {
        self.listing == Listing::Listed
    }

    fn state(&self, world: &World) -> ListedState {
        ListedState {
            game_mode: self.game_mode,
            latency: world
                .get::<Latency>(self.connection)
                .map_or(0, |latency| latency.0),
            hat: self.hat,
        }
    }
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct HatShown(bool);

impl PlayerList {
    fn position(&self, session: PlayerSession) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| entry.session == session)
    }

    fn everyone(&self) -> Option<PacketTarget> {
        player_set(self.entries.iter().map(|entry| entry.session))
    }

    fn others(&self, session: PlayerSession) -> Option<PacketTarget> {
        player_set(
            self.entries
                .iter()
                .map(|entry| entry.session)
                .filter(|&other| other != session),
        )
    }

    fn holders(&self, session: PlayerSession, listing: Listing) -> Option<PacketTarget> {
        match listing {
            Listing::Listed => self.everyone(),
            Listing::Unlisted => Some(PacketTarget::SinglePlayer(session)),
        }
    }
}

fn player_set(sessions: impl Iterator<Item = PlayerSession>) -> Option<PacketTarget> {
    let sessions: SmallVec<[PlayerSession; 8]> = sessions.collect();
    (!sessions.is_empty()).then_some(PacketTarget::PlayerSet(sessions))
}

pub(crate) struct Joined {
    pub(crate) at: usize,
    session: PlayerSession,
    game_mode: GameMode,
}

pub(crate) fn joined(packets: &[OutboundPlayerPacket]) -> SmallVec<[Joined; 2]> {
    packets
        .iter()
        .enumerate()
        .filter_map(|(at, packet)| match (&packet.target, &packet.data) {
            (&PacketTarget::SinglePlayer(session), PacketPayload::PlayerLogin(login)) => {
                Some(Joined {
                    at,
                    session,
                    game_mode: login.player_spawn_info.game_mode,
                })
            }
            _ => None,
        })
        .collect()
}

pub(crate) fn join(
    world: &mut World,
    joined: &[Joined],
    game_modes: &[OutboundGameMode],
    listings: &[OutboundListing],
    own: &mut Vec<OutboundPlayerPacket>,
    packets: &mut Vec<OutboundPlayerPacket>,
) {
    if joined.is_empty() || !world.contains_resource::<PlayerList>() {
        return;
    }
    world.resource_scope(|world, mut list: Mut<PlayerList>| {
        for joined in joined {
            if list.position(joined.session).is_some() {
                continue;
            }
            let game_mode = game_modes
                .iter()
                .rev()
                .find(|change| change.session == joined.session)
                .map_or(joined.game_mode, |change| change.game_mode);
            let listing = listings
                .iter()
                .rev()
                .find(|change| change.session == joined.session)
                .map_or(Listing::Listed, |change| change.listing);
            let Some(anchor) = world
                .get_resource::<SessionAnchors>()
                .and_then(|anchors| anchors.get(joined.session))
            else {
                continue;
            };
            let (Some(profile), Some(connection)) = (
                world.get::<GameProfile>(anchor),
                world
                    .get::<SessionConnection>(anchor)
                    .map(SessionConnection::entity),
            ) else {
                continue;
            };
            let uuid = profile.id;
            let profile =
                match ListedProfile::encode(uuid, &profile.username, &profile.properties) {
                    Ok(profile) => profile,
                    Err(error) => {
                        tracing::warn!(%uuid, "the list entry of a joiner did not encode: {error:#}");
                        continue;
                    }
                };
            let entry = Entry {
                session: joined.session,
                connection,
                uuid,
                profile,
                game_mode,
                hat: world
                    .get::<HatShown>(connection)
                    .is_some_and(|hat| hat.0),
                listing,
            };
            if entry.is_listed()
                && let Some(others) = list.everyone()
            {
                match entry_packet(&entry.profile, entry.state(world)) {
                    Ok(packet) => packets.push(to_target(others, PacketPayload::PlayerInfo(packet))),
                    Err(error) => {
                        tracing::warn!(%uuid, "the list entry of a joiner did not encode: {error:#}");
                    }
                }
            }
            list.entries.push(entry);
            let entries = list
                .entries
                .iter()
                .filter(|entry| entry.is_listed() || entry.session == joined.session)
                .map(|entry| (&entry.profile, entry.state(world)));
            match join_packets(entries) {
                Ok(full) => own.extend(
                    full.into_iter()
                        .map(|packet| to(joined.session, PacketPayload::PlayerInfo(packet))),
                ),
                Err(error) => {
                    tracing::warn!("the player list of a joiner did not encode: {error:#}");
                }
            }
        }
    });
}

pub(crate) fn change_listings(
    world: &mut World,
    listings: &[OutboundListing],
    packets: &mut Vec<OutboundPlayerPacket>,
) {
    if listings.is_empty() || !world.contains_resource::<PlayerList>() {
        return;
    }
    world.resource_scope(|world, mut list: Mut<PlayerList>| {
        for change in listings {
            let Some(entry) = list
                .entries
                .iter_mut()
                .find(|entry| entry.session == change.session && entry.listing != change.listing)
            else {
                continue;
            };
            entry.listing = change.listing;
            let packet = match change.listing {
                Listing::Listed => entry_packet(&entry.profile, entry.state(world)),
                Listing::Unlisted => unlisted_packet(entry.uuid),
            };
            let Some(others) = list.others(change.session) else {
                continue;
            };
            match packet {
                Ok(packet) => packets.push(to_target(others, PacketPayload::PlayerInfo(packet))),
                Err(error) => tracing::warn!("a change of a listing did not encode: {error:#}"),
            }
        }
    });
    if !packets.is_empty() {
        world.write_message_batch(packets.drain(..));
    }
}

pub(crate) fn change_game_modes(
    world: &mut World,
    game_modes: &[OutboundGameMode],
    packets: &mut Vec<OutboundPlayerPacket>,
) {
    let Some(mut list) = world.get_resource_mut::<PlayerList>() else {
        return;
    };
    for change in game_modes {
        let Some(entry) = list
            .entries
            .iter_mut()
            .find(|entry| entry.session == change.session)
        else {
            continue;
        };
        if entry.game_mode == change.game_mode {
            continue;
        }
        entry.game_mode = change.game_mode;
        let (uuid, listing) = (entry.uuid, entry.listing);
        match game_mode_packet(uuid, change.game_mode) {
            Ok(packet) => packets.extend(
                list.holders(change.session, listing)
                    .map(|holders| to_target(holders, PacketPayload::PlayerInfo(packet))),
            ),
            Err(error) => tracing::warn!("a game mode update did not encode: {error:#}"),
        }
    }
    if !packets.is_empty() {
        world.write_message_batch(packets.drain(..));
    }
}

pub(crate) fn remove_departed(world: &mut World, packets: &mut Vec<OutboundPlayerPacket>) {
    let Some(mut list) = world.get_resource_mut::<PlayerList>() else {
        return;
    };
    if list.departed.is_empty() {
        return;
    }
    let everyone = list.everyone();
    for uuid in list.departed.drain(..) {
        let Some(everyone) = &everyone else {
            continue;
        };
        match remove_packet(uuid) {
            Ok(packet) => packets.push(to_target(
                everyone.clone(),
                PacketPayload::PlayerInfo(packet),
            )),
            Err(error) => {
                tracing::warn!("the removal of a list entry did not encode: {error:#}");
            }
        }
    }
    if !packets.is_empty() {
        world.write_message_batch(packets.drain(..));
    }
}

fn leave(leave: On<Leave>, mut list: ResMut<PlayerList>) {
    let list = &mut *list;
    let left = list
        .entries
        .extract_if(.., |entry| entry.uuid == leave.profile.id)
        .map(|entry| entry.uuid);
    list.departed.extend(left);
}

fn configure_hat(
    on: On<Received<ConfigurationInformation<'static>>>,
    hats: Query<&mut HatShown>,
    commands: Commands,
) {
    if let Some(packet) = on.packet() {
        record_hat(
            on.entity,
            packet.0.displayed_skin_parts.hat(),
            hats,
            commands,
        );
    }
}

fn play_hat(
    on: On<Received<GameInformation<'static>>>,
    hats: Query<&mut HatShown>,
    commands: Commands,
) {
    if let Some(packet) = on.packet() {
        record_hat(
            on.entity,
            packet.0.displayed_skin_parts.hat(),
            hats,
            commands,
        );
    }
}

fn record_hat(
    connection: Entity,
    hat: bool,
    mut hats: Query<&mut HatShown>,
    mut commands: Commands,
) {
    match hats.get_mut(connection) {
        Ok(mut held) => {
            held.set_if_neq(HatShown(hat));
        }
        Err(_) if hat => {
            commands.entity(connection).try_insert(HatShown(hat));
        }
        Err(_) => {}
    }
}

fn send_hats(
    hats: Populated<(Entity, &HatShown), Changed<HatShown>>,
    mut list: ResMut<PlayerList>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
) {
    for (connection, &HatShown(hat)) in &hats {
        let Some(entry) = list
            .entries
            .iter_mut()
            .find(|entry| entry.connection == connection && entry.hat != hat)
        else {
            continue;
        };
        entry.hat = hat;
        let (session, uuid, listing) = (entry.session, entry.uuid, entry.listing);
        let Some(holders) = list.holders(session, listing) else {
            continue;
        };
        match hat_packet(uuid, hat) {
            Ok(packet) => {
                writer.write(to_target(holders, PacketPayload::PlayerInfo(packet)));
            }
            Err(error) => tracing::warn!("a hat update did not encode: {error:#}"),
        }
    }
}

fn latency_due(mut ticks: Local<u32>) -> bool {
    *ticks = ticks.saturating_add(1);
    let due = *ticks >= LATENCY_PERIOD_TICKS;
    if due {
        *ticks = 0;
    }
    due
}

fn send_latency(
    list: Res<PlayerList>,
    latencies: Query<&Latency>,
    mut entries: Local<Vec<PlayerListEntry<'static>>>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
) {
    let latency = |entry: &Entry| {
        let latency = latencies
            .get(entry.connection)
            .map_or(0, |latency| latency.0);
        latency_entry(entry.uuid, latency)
    };
    let mut send = |target: PacketTarget, entries: &[PlayerListEntry<'static>]| match latency_packet(
        entries,
    ) {
        Ok(packet) => {
            writer.write(to_target(target, PacketPayload::PlayerInfo(packet)));
        }
        Err(error) => tracing::warn!("the latency update did not encode: {error:#}"),
    };
    entries.clear();
    entries.extend(
        list.entries
            .iter()
            .filter(|entry| entry.is_listed())
            .map(latency),
    );
    if !entries.is_empty()
        && let Some(everyone) = list.everyone()
    {
        send(everyone, &entries);
    }
    for entry in list.entries.iter().filter(|entry| !entry.is_listed()) {
        send(PacketTarget::SinglePlayer(entry.session), &[latency(entry)]);
    }
}
