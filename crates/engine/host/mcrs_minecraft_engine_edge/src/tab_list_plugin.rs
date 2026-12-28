use bevy_app::{App, Plugin, Update};
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::message::{MessageWriter, Messages};
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Changed, Local, Query, Res, ResMut};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::{any_match_filter, any_with_component, on_message};
use bevy_ecs::world::{Mut, World};
use mcrs_minecraft_engine_bridge::{HostAnchorRef, Latency, SessionConnection};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_channel::OnlinePlayers;
use mcrs_minecraft_engine_connection::server_side_connection_event::Leave;
use mcrs_minecraft_engine_host::HostNoticeSystems;
use mcrs_minecraft_engine_player_state::{ClientInfoPlugin, PlayerAppearance};
use mcrs_minecraft_engine_session::{PlayerSession, Session, SessionAnchors};
use mcrs_minecraft_engine_shared::{GameProfile, RowSight};
use mcrs_minecraft_engine_tab_list::{
    OutboundTabNode, OutboundTabPlayer, TabLook, TabPlayerChanges, TabTreePlugin, ViewsList,
};
use mcrs_minecraft_engine_tab_tables::{NewTabPlayer, TabLists, TabWorld};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_item_registries::registry_names::{ListedNames, RegistryNames};
use mcrs_minecraft_replication_codec::ListedProfile;
use smallvec::SmallVec;

pub struct TabListPlugin;

impl Plugin for TabListPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(TabTreePlugin);
        app.init_resource::<TabLists>();
        if !app.is_plugin_added::<ClientInfoPlugin>() {
            app.add_plugins(ClientInfoPlugin);
        }
        app.add_observer(leave);
        app.add_observer(measure_first);
        app.add_systems(
            Update,
            (
                receive_nodes.run_if(on_message::<OutboundTabNode>),
                receive_views.run_if(views_changed),
                show_hats.run_if(any_match_filter::<Changed<PlayerAppearance>>),
                measure_latency.run_if(any_with_component::<Latency>),
                send_changes.run_if(lists_changed),
            )
                .chain()
                .in_set(HostNoticeSystems::TabList),
        );
    }
}

pub(crate) struct Joined {
    pub(crate) at: usize,
    pub(crate) session: PlayerSession,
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
    joined: &[Joined],
    reports: &[OutboundTabPlayer],
    own: &mut Vec<OutboundPlayerPacket>,
    packets: &mut Vec<OutboundPlayerPacket>,
) {
    with_lists(world, |world, lists| {
        let joiners = joined
            .iter()
            .filter_map(|joined| new_player(world, dimension, joined, reports));
        let name_order = world
            .get_resource::<OnlinePlayers>()
            .into_iter()
            .flat_map(|online| online.iter().map(|(uuid, _)| uuid));
        let names = RegistryNames::listed_in(world);
        lists.join(joiners, name_order, &names, own, packets);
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
    let profile = ListedProfile::new(*uuid, username, properties.clone())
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
        hat: world
            .get::<PlayerAppearance>(connection)
            .is_some_and(|appearance| appearance.skin_parts.hat()),
        latency: world
            .get::<Latency>(connection)
            .map_or(0, |latency| latency.0),
        report: report.unwrap_or(OutboundTabPlayer {
            session: joined.session,
            game_mode: joined.game_mode,
            sight: RowSight::default(),
            look: TabLook::default(),
            views: None,
        }),
    })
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
        let names = RegistryNames::listed_in(world);
        for report in reports {
            lists.change(dimension, report, &names);
        }
        lists.flush(&names, packets);
    });
    write(world, packets);
}

pub(crate) fn change_nodes(world: &mut World, dimension: Entity, nodes: Vec<OutboundTabNode>) {
    if nodes.is_empty() {
        return;
    }
    with_lists(world, |world, lists| {
        let names = RegistryNames::listed_in(world);
        for node in nodes {
            lists.change_node(TabWorld::Dimension(dimension), node, &names);
        }
    });
}

pub(crate) fn close_dimension(world: &mut World, dimension: Entity) {
    if let Some(mut lists) = world.get_resource_mut::<TabLists>() {
        lists.close(dimension);
    }
}

pub(crate) fn finish(world: &mut World, packets: &mut Vec<OutboundPlayerPacket>) {
    with_lists(world, |world, lists| {
        lists.finish(&RegistryNames::listed_in(world), packets);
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

fn leave(leave: On<Leave>, mut lists: ResMut<TabLists>) {
    lists.leave(leave.profile.id);
}

fn receive_nodes(
    mut nodes: ResMut<Messages<OutboundTabNode>>,
    mut lists: ResMut<TabLists>,
    listed: ListedNames,
) {
    let names = listed.get();
    for node in nodes.drain() {
        lists.change_node(TabWorld::Host, node, &names);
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

fn show_hats(
    changed: Query<(&HostAnchorRef, &PlayerAppearance), Changed<PlayerAppearance>>,
    sessions: Query<&Session>,
    mut lists: ResMut<TabLists>,
) {
    for (anchor, appearance) in &changed {
        if let Ok(session) = sessions.get(anchor.0) {
            lists.show_hat(session.0, appearance.skin_parts.hat());
        }
    }
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn lists_changed(lists: Res<TabLists>) -> bool {
    lists.is_changed()
}

fn send_changes(
    mut lists: ResMut<TabLists>,
    listed: ListedNames,
    mut packets: Local<Vec<OutboundPlayerPacket>>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
) {
    lists.flush(&listed.get(), &mut packets);
    writer.write_batch(packets.drain(..));
}

fn measure_first(
    answer: On<Add<Latency>>,
    anchors: Query<&HostAnchorRef>,
    sessions: Query<&Session>,
    mut lists: ResMut<TabLists>,
) {
    let session = anchors
        .get(answer.entity)
        .and_then(|anchor| sessions.get(anchor.0));
    if let Ok(session) = session {
        lists.measure_first(session.0);
    }
}

fn measure_latency(latencies: Query<&Latency>, mut lists: ResMut<TabLists>) {
    lists.measure(&|connection| latencies.get(connection).map_or(0, |latency| latency.0));
}
