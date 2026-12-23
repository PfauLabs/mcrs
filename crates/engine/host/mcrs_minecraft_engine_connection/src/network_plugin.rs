use crate::status_publisher::{insert_status, refresh_status, status_due};
use crate::{BridgeTelemetry, InboundRateLimit, ServerSideConnection, TickWake, run_event_loop};
use crate::{NetworkSet, PreGamePass, add_pre_game_pass};
use bevy_app::{App, AppExit, Plugin, PostStartup, Update};
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::Res;
use bevy_ecs::world::{Mut, World};
use mcrs_minecraft_engine_packet_events::PacketDispatcher;
use mcrs_minecraft_nbt::NbtBudget;
use mcrs_minecraft_network::{KeepAliveSource, certificate_hash_to_hex};
use mcrs_minecraft_network_server::{
    AcceptOutcomes, AcceptedConnection, BungeeCordTrust, DisconnectTexts, ListenError,
    ListenSettings, Upstream, default_favicon, listen,
};
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol_translation::{Selector, Transform};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use tokio::runtime::{Handle, Runtime};
use tokio::sync::mpsc::Receiver;
use tokio::sync::watch;

pub struct NetworkPlugin {
    pub address: SocketAddr,
    pub announce_on_lan: bool,
    pub max_players: u32,
    pub motd: String,
    pub favicon: Option<String>,
    pub accepts_transfers: bool,
    pub hide_online_players: bool,
    pub enable_status: bool,
    pub rate_limit: InboundRateLimit,
    pub nbt_budget: NbtBudget,
    pub per_ip_accept_limit: bool,
    pub bungeecord: Option<BungeeCordTrust>,
    pub upstreams: Vec<Upstream>,
    pub disconnect: DisconnectTexts,
    pub selector: Selector,
}

impl Default for NetworkPlugin {
    fn default() -> Self {
        Self {
            address: SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 25565).into(),
            announce_on_lan: true,
            max_players: 20,
            motd: "mcrs Server".to_owned(),
            favicon: Some(default_favicon()),
            accepts_transfers: false,
            hide_online_players: false,
            enable_status: true,
            rate_limit: InboundRateLimit::default(),
            nbt_budget: NbtBudget::default(),
            per_ip_accept_limit: true,
            bungeecord: None,
            upstreams: Vec::new(),
            disconnect: DisconnectTexts::default(),
            selector: Selector::default(),
        }
    }
}

#[derive(Resource, Clone, Copy, Debug)]
pub struct BoundAddress(pub SocketAddr);

#[derive(Resource, Clone, Copy, Debug)]
pub struct WebTransportEndpoint {
    pub address: SocketAddr,
    pub certificate_hash: [u8; 32],
}

#[derive(Resource)]
pub struct Accepting(watch::Receiver<AcceptOutcomes>);

impl Accepting {
    #[must_use]
    pub fn outcomes(&self) -> AcceptOutcomes {
        *self.0.borrow()
    }
}

#[derive(Resource)]
pub struct NetworkRuntime(Runtime);

impl NetworkRuntime {
    #[must_use]
    pub fn handle(&self) -> &Handle {
        self.0.handle()
    }
}

impl WebTransportEndpoint {
    pub fn certificate_hash_hex(&self) -> String {
        certificate_hash_to_hex(&self.certificate_hash)
    }
}

impl Plugin for NetworkPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) = build_plugin(app, self) {
            tracing::error!("the network did not start: {error}");
            app.world_mut().write_message(AppExit::error());
        }
    }
}

fn build_plugin(app: &mut App, plugin: &NetworkPlugin) -> Result<(), ListenError> {
    let runtime = Runtime::new()?;
    add_pre_game_pass(app);
    let wake = Some(
        app.world_mut()
            .get_resource_or_init::<TickWake>()
            .pre_game_waker(),
    );
    let listening = listen(
        ListenSettings {
            address: plugin.address,
            announce_on_lan: plugin.announce_on_lan,
            max_players: plugin.max_players,
            motd: plugin.motd.clone(),
            favicon: plugin.favicon.clone(),
            accepts_transfers: plugin.accepts_transfers,
            hide_online_players: plugin.hide_online_players,
            enable_status: plugin.enable_status,
            per_ip_accept_limit: plugin.per_ip_accept_limit,
            bungeecord: plugin.bungeecord.clone(),
            upstreams: plugin.upstreams.clone(),
            disconnect: plugin.disconnect.clone(),
            keep_alive: KeepAliveSource::Connection,
            selector: plugin.selector,
            wake,
        },
        runtime.handle(),
    )?;

    app.insert_resource(NetworkRuntime(runtime));
    app.insert_resource(BoundAddress(listening.address));
    app.insert_resource(Accepting(listening.outcomes));
    app.insert_resource(plugin.rate_limit);
    insert_status(app, listening.status);
    app.add_systems(
        Update,
        refresh_status
            .run_if(status_due)
            .in_set(NetworkSet::RefreshStatus),
    );
    if let Some(webtransport) = listening.webtransport {
        app.insert_resource(WebTransportEndpoint {
            address: webtransport.address,
            certificate_hash: webtransport.certificate_hash,
        });
    }

    let mut pending = Some(listening.accept);
    let start_accept_loop = move || {
        if let Some(pending) = pending.take() {
            pending.start();
        }
    };
    app.add_systems(PostStartup, start_accept_loop);
    add_connection_spawner(app, listening.connections);
    app.world_mut()
        .get_resource_or_insert_with(PacketDispatcher::serverbound)
        .set_nbt_budget(plugin.nbt_budget);
    app.init_resource::<BridgeTelemetry>();
    app.add_systems(PreGamePass, run_event_loop.in_set(NetworkSet::ReadPackets));

    Ok(())
}

#[derive(Resource)]
struct NewConnections(Receiver<AcceptedConnection<Transform>>);

fn add_connection_spawner(
    app: &mut App,
    new_sessions_recv: Receiver<AcceptedConnection<Transform>>,
) {
    app.insert_resource(NewConnections(new_sessions_recv));
    app.add_systems(
        PreGamePass,
        spawn_new_raw_connections
            .run_if(connections_pending)
            .in_set(NetworkSet::SpawnConnections),
    );
}

fn connections_pending(new: Res<NewConnections>) -> bool {
    !new.0.is_empty()
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::exclusive_system,
        reason = "spawns the accepted connections at once, so the systems later in `PreGamePass` see them in the same pass"
    )
)]
fn spawn_new_raw_connections(world: &mut World) {
    world.try_resource_scope(|world, mut new: Mut<NewConnections>| {
        for _ in 0..new.0.len() {
            match new.0.try_recv() {
                Ok(AcceptedConnection { raw, identity }) => {
                    let mut connection =
                        world.spawn((ServerSideConnection { raw }, ConnectionState::Login));
                    if let Some(identity) = identity {
                        connection.insert(identity);
                    }
                }
                Err(_) => break,
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_network::certificate_hash_from_hex;

    #[test]
    fn a_published_certificate_hash_round_trips_through_its_hex() {
        let endpoint = WebTransportEndpoint {
            address: "127.0.0.1:25565".parse().unwrap(),
            certificate_hash: std::array::from_fn(|i| (i * 7 + 3) as u8),
        };
        let parsed = certificate_hash_from_hex(&endpoint.certificate_hash_hex()).unwrap();
        assert_eq!(parsed, endpoint.certificate_hash);
    }
}
