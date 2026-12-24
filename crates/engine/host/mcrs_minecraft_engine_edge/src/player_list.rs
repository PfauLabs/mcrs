use bevy_app::{App, Plugin, Update};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Changed, Commands, Component, Local, Populated, Query, ResMut};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::world::{Mut, World};
use mcrs_minecraft_engine_bridge::{Latency, SessionConnection};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_connection::server_side_connection_event::Leave;
use mcrs_minecraft_engine_host::HostNoticeSystems;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_session::{PlayerSession, SessionAnchors};
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_engine_tab_list::{OutboundTabPlayer, RowLook};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::configuration::ServerboundClientInformation as ConfigurationInformation;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundClientInformation as GameInformation;
use mcrs_minecraft_replication::Listing;
use mcrs_minecraft_replication_codec::ListedProfile;
use smallvec::SmallVec;

use crate::tab_lists::{NewTabPlayer, TabLists};

const LATENCY_PERIOD_TICKS: u32 = 600;

pub struct PlayerListPlugin;

impl Plugin for PlayerListPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TabLists>();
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

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct HatShown(bool);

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
    joined: &Joined,
    reports: &[OutboundTabPlayer],
    own: &mut Vec<OutboundPlayerPacket>,
    packets: &mut Vec<OutboundPlayerPacket>,
) {
    with_lists(world, |world, lists| {
        if !lists.holds(joined.session)
            && let Some(joiner) = new_player(world, joined, reports)
        {
            lists.join(joiner, &latency_in(world), own, packets);
        }
    });
}

fn new_player(
    world: &World,
    joined: &Joined,
    reports: &[OutboundTabPlayer],
) -> Option<NewTabPlayer> {
    let anchor = world
        .get_resource::<SessionAnchors>()?
        .get(joined.session)?;
    let GameProfile {
        id: uuid,
        username,
        properties,
    } = world.get(anchor)?;
    let connection = world.get::<SessionConnection>(anchor)?.entity();
    let profile = ListedProfile::encode(*uuid, username, properties)
        .inspect_err(|error| {
            tracing::warn!(%uuid, "the list entry of a joiner did not encode: {error:#}");
        })
        .ok()?;
    let report = reports
        .iter()
        .rfind(|report| report.session == joined.session)
        .cloned();
    Some(NewTabPlayer {
        uuid: *uuid,
        connection,
        profile,
        hat: world.get::<HatShown>(connection).is_some_and(|hat| hat.0),
        report: report.unwrap_or(OutboundTabPlayer {
            session: joined.session,
            game_mode: joined.game_mode,
            listing: Listing::Listed,
            look: RowLook::default(),
        }),
    })
}

pub(crate) fn change_listings(
    world: &mut World,
    reports: &[OutboundTabPlayer],
    packets: &mut Vec<OutboundPlayerPacket>,
) {
    if reports.is_empty() {
        return;
    }
    with_lists(world, |world, lists| {
        for report in reports {
            if !lists.lists(report) {
                lists.change(report, packets);
            }
        }
        lists.flush(&latency_in(world), packets);
    });
    write(world, packets);
}

pub(crate) fn change_players(
    world: &mut World,
    reports: &[OutboundTabPlayer],
    packets: &mut Vec<OutboundPlayerPacket>,
) {
    if reports.is_empty() {
        return;
    }
    with_lists(world, |world, lists| {
        for report in reports {
            lists.change(report, packets);
        }
        lists.flush(&latency_in(world), packets);
    });
    write(world, packets);
}

pub(crate) fn remove_departed(world: &mut World, packets: &mut Vec<OutboundPlayerPacket>) {
    with_lists(world, |world, lists| {
        lists.remove_departed(&latency_in(world), packets);
    });
    write(world, packets);
}

fn with_lists(world: &mut World, run: impl FnOnce(&World, &mut TabLists)) {
    if world.contains_resource::<TabLists>() {
        world.resource_scope(|world, mut lists: Mut<TabLists>| run(world, &mut lists));
    }
}

fn write(world: &mut World, packets: &mut Vec<OutboundPlayerPacket>) {
    if !packets.is_empty() {
        world.write_message_batch(packets.drain(..));
    }
}

fn latency_in(world: &World) -> impl Fn(Entity) -> i32 {
    |connection| {
        world
            .get::<Latency>(connection)
            .map_or(0, |latency| latency.0)
    }
}

fn leave(leave: On<Leave>, mut lists: ResMut<TabLists>) {
    lists.leave(leave.profile.id);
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
    latencies: Query<&Latency>,
    mut lists: ResMut<TabLists>,
    mut packets: Local<Vec<OutboundPlayerPacket>>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
) {
    for (connection, &HatShown(hat)) in &hats {
        lists.show_hat(connection, hat);
    }
    lists.flush(&latency_of(&latencies), &mut packets);
    writer.write_batch(packets.drain(..));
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
    latencies: Query<&Latency>,
    mut lists: ResMut<TabLists>,
    mut packets: Local<Vec<OutboundPlayerPacket>>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
) {
    lists.measure(&latency_of(&latencies), &mut packets);
    writer.write_batch(packets.drain(..));
}

fn latency_of(latencies: &Query<&Latency>) -> impl Fn(Entity) -> i32 {
    |connection| latencies.get(connection).map_or(0, |latency| latency.0)
}
