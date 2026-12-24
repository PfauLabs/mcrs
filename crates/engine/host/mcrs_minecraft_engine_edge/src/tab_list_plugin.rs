use bevy_app::{App, Plugin, Update};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageWriter, Messages};
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Changed, Commands, Component, Local, Populated, Query, Res, ResMut};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::world::{Mut, World};
use mcrs_minecraft_engine_bridge::{Latency, SessionConnection};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_connection::server_side_connection_event::Leave;
use mcrs_minecraft_engine_host::HostNoticeSystems;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_session::{PlayerSession, Session, SessionAnchors};
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_engine_tab_list::{
    OutboundTabNode, OutboundTabPlayer, TabLook, TabPlayerChanges, TabTreePlugin, ViewsList,
};
use mcrs_minecraft_engine_tab_tables::{NewTabPlayer, TabLists, TabWorld};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::configuration::ServerboundClientInformation as ConfigurationInformation;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundClientInformation as GameInformation;
use mcrs_minecraft_replication::Listing;
use mcrs_minecraft_replication_codec::ListedProfile;
use smallvec::SmallVec;

const LATENCY_PERIOD_TICKS: u32 = 600;

pub struct TabListPlugin;

impl Plugin for TabListPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(TabTreePlugin);
        app.init_resource::<TabLists>();
        app.add_observer(leave);
        app.add_observer(configure_hat);
        app.add_observer(play_hat);
        app.add_systems(
            Update,
            (
                receive_nodes.run_if(on_message::<OutboundTabNode>),
                receive_views.run_if(views_changed),
                show_hats,
                send_changes.run_if(lists_changed),
                send_latency.run_if(latency_due),
            )
                .chain()
                .in_set(HostNoticeSystems::TabList),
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
    dimension: Entity,
    joined: &Joined,
    reports: &[OutboundTabPlayer],
    own: &mut Vec<OutboundPlayerPacket>,
    packets: &mut Vec<OutboundPlayerPacket>,
) {
    with_lists(world, |world, lists| {
        if !lists.holds(joined.session)
            && let Some(joiner) = new_player(world, dimension, joined, reports)
        {
            lists.join(joiner, &latency_in(world), own, packets);
        }
    });
}

fn new_player(
    world: &World,
    dimension: Entity,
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
        username: username.clone(),
        dimension,
        session_list: world.get::<ViewsList>(anchor).map(|views| views.0),
        hat: world.get::<HatShown>(connection).is_some_and(|hat| hat.0),
        report: report.unwrap_or(OutboundTabPlayer {
            session: joined.session,
            game_mode: joined.game_mode,
            listing: Listing::Listed,
            look: TabLook::default(),
            views: None,
        }),
    })
}

pub(crate) fn change_listings(
    world: &mut World,
    dimension: Entity,
    reports: &[OutboundTabPlayer],
    packets: &mut Vec<OutboundPlayerPacket>,
) {
    if reports.is_empty() {
        return;
    }
    with_lists(world, |world, lists| {
        for report in reports {
            if !lists.lists(report) {
                lists.change(dimension, report);
            }
        }
        lists.flush(&latency_in(world), packets);
    });
    write(world, packets);
}

pub(crate) fn change_players(
    world: &mut World,
    dimension: Entity,
    reports: &[OutboundTabPlayer],
    packets: &mut Vec<OutboundPlayerPacket>,
) {
    if reports.is_empty() {
        return;
    }
    with_lists(world, |world, lists| {
        for report in reports {
            lists.change(dimension, report);
        }
        lists.flush(&latency_in(world), packets);
    });
    write(world, packets);
}

pub(crate) fn change_nodes(world: &mut World, dimension: Entity, nodes: Vec<OutboundTabNode>) {
    if nodes.is_empty() {
        return;
    }
    if let Some(mut lists) = world.get_resource_mut::<TabLists>() {
        for node in nodes {
            lists.change_node(TabWorld::Dimension(dimension), node);
        }
    }
}

pub(crate) fn close_dimension(world: &mut World, dimension: Entity) {
    if let Some(mut lists) = world.get_resource_mut::<TabLists>() {
        lists.close(dimension);
    }
}

pub(crate) fn finish(world: &mut World, packets: &mut Vec<OutboundPlayerPacket>) {
    with_lists(world, |world, lists| {
        lists.finish(&latency_in(world), packets);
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

fn receive_nodes(mut nodes: ResMut<Messages<OutboundTabNode>>, mut lists: ResMut<TabLists>) {
    for node in nodes.drain() {
        lists.change_node(TabWorld::Host, node);
    }
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn views_changed(changes: Res<TabPlayerChanges>) -> bool {
    !changes.is_empty()
}

fn receive_views(
    mut changes: ResMut<TabPlayerChanges>,
    sessions: Query<(&Session, Option<&ViewsList>)>,
    mut lists: ResMut<TabLists>,
) {
    for viewer in changes.drain() {
        if let Ok((session, views)) = sessions.get(viewer) {
            lists.view_from_session(session.0, views.map(|views| views.0));
        }
    }
}

fn show_hats(hats: Populated<(Entity, &HatShown), Changed<HatShown>>, mut lists: ResMut<TabLists>) {
    for (connection, &HatShown(hat)) in &hats {
        lists.show_hat(connection, hat);
    }
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn lists_changed(lists: Res<TabLists>) -> bool {
    lists.is_changed()
}

fn send_changes(
    latencies: Query<&Latency>,
    mut lists: ResMut<TabLists>,
    mut packets: Local<Vec<OutboundPlayerPacket>>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
) {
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
