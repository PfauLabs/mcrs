use crate::configuration::{HoldsVanillaPack, on_configuration_packet, on_start_configuration};
use crate::connection::{ClientPlayTable, flush, on_keep_alive, receive_packets};
use crate::connection_end::{ConnectionEnded, on_disconnect};
#[cfg(not(target_family = "wasm"))]
use crate::join::ClientRuntime;
use crate::join::{
    CancelJoin, ClientAccount, JoinRequest, LeaveRequest, cancel_joins, collect_joins,
    leave_sessions, start_joins,
};
use bevy_app::{App, Plugin, Update};
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};
use mcrs_minecraft_engine_packet_events::PlayTable;
#[cfg(not(target_family = "wasm"))]
use tokio::runtime::Runtime;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClientNetworkSystems {
    Receive,
    Deliver,
    Flush,
}

pub struct ClientNetworkPlugin {
    pub holds_vanilla_pack: bool,
    pub play: Option<PlayTable>,
    pub account: Option<ClientAccount>,
}

impl Plugin for ClientNetworkPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<JoinRequest>()
            .add_message::<LeaveRequest>()
            .add_message::<CancelJoin>()
            .add_message::<ConnectionEnded>();
        #[cfg(not(target_family = "wasm"))]
        match Runtime::new() {
            Ok(runtime) => {
                app.insert_resource(ClientRuntime(runtime));
            }
            Err(error) => {
                tracing::error!("the client network runtime did not start: {error}");
                app.world_mut().write_message(bevy_app::AppExit::error());
                return;
            }
        }
        app.configure_sets(
            Update,
            (ClientNetworkSystems::Receive, ClientNetworkSystems::Flush).chain(),
        );
        app.add_systems(Update, flush.in_set(ClientNetworkSystems::Flush));
        add_packet_observers(app);
        if self.holds_vanilla_pack {
            app.insert_resource(HoldsVanillaPack);
        }
        if let Some(account) = &self.account {
            app.insert_resource(account.clone());
        }
        if let Some(play) = self.play {
            app.insert_resource(ClientPlayTable(play));
        }

        app.add_systems(
            Update,
            (
                leave_sessions.run_if(on_message::<LeaveRequest>),
                cancel_joins.run_if(on_message::<CancelJoin>),
                start_joins.run_if(on_message::<JoinRequest>),
                (collect_joins, receive_packets)
                    .chain()
                    .in_set(ClientNetworkSystems::Deliver),
            )
                .chain()
                .in_set(ClientNetworkSystems::Receive),
        );
    }
}

pub(crate) fn add_packet_observers(app: &mut App) {
    use mcrs_minecraft_protocol::configuration;
    app.add_observer(
        on_configuration_packet::<configuration::ClientboundSelectKnownPacks<'static>>,
    );
    app.add_observer(on_configuration_packet::<configuration::ClientboundRegistryData<'static>>);
    app.add_observer(
        on_configuration_packet::<configuration::ClientboundUpdateEnabledFeatures<'static>>,
    );
    app.add_observer(on_configuration_packet::<configuration::ClientboundUpdateTags<'static>>);
    app.add_observer(on_configuration_packet::<configuration::ClientboundKeepAlive>);
    app.add_observer(on_configuration_packet::<configuration::ClientboundDisconnect<'static>>);
    app.add_observer(on_configuration_packet::<configuration::ClientboundFinishConfiguration>);
    app.add_observer(on_disconnect);
    app.add_observer(on_start_configuration);
    app.add_observer(on_keep_alive);
}

#[cfg(test)]
#[cfg(not(target_family = "wasm"))]
mod tests {
    use super::*;
    use crate::configuration::{RegistriesReceived, finish_configuration};
    use crate::connection::ClientConnection;
    use crate::connection_end::ConnectionEnd;
    use crate::join::{ClientSession, PendingJoin};
    use bevy_ecs::entity::Entity;
    use bevy_ecs::prelude::{Commands, On, Query, ResMut, With};
    use bevy_ecs::resource::Resource;
    use bytes::{Bytes, BytesMut};
    use mcrs_minecraft_client_fixtures::Server;
    use mcrs_minecraft_core::VERSION;
    use mcrs_minecraft_engine_packet_events::PacketDispatcher;
    use mcrs_minecraft_engine_packet_events::Received;
    use mcrs_minecraft_item_stack_fixtures::raw_text;
    use mcrs_minecraft_network::join::Configuration;
    use mcrs_minecraft_network::{Instant, OutboundReceiver, RawConnection, ReceivedPacket};
    use mcrs_minecraft_protocol::CompressionThreshold;
    use mcrs_minecraft_protocol::ConnectionState;
    use mcrs_minecraft_protocol::Decode;
    use mcrs_minecraft_protocol::VarInt;
    use mcrs_minecraft_protocol::configuration::ClientboundDisconnect as ConfigurationDisconnect;
    use mcrs_minecraft_protocol::configuration::Entry;
    use mcrs_minecraft_protocol::configuration::KnownPack;
    use mcrs_minecraft_protocol::configuration::ServerboundFinishConfiguration;
    use mcrs_minecraft_protocol::configuration::{
        ClientboundFinishConfiguration, ClientboundRegistryData, ClientboundSelectKnownPacks,
        ClientboundUpdateEnabledFeatures, ClientboundUpdateTags, RegistryTags, TagGroup,
    };
    use mcrs_minecraft_protocol::decode::PacketDecoder;
    use mcrs_minecraft_protocol::game::ClientboundStartConfiguration;
    use mcrs_minecraft_protocol::game::ServerboundConfigurationAcknowledged;
    use mcrs_minecraft_protocol::game::{
        ClientboundBundleDelimiter, ClientboundDisconnect, ClientboundKeepAlive as GameKeepAlive,
    };
    use mcrs_minecraft_protocol::{Encode, Packet};
    use mcrs_minecraft_resource::{EnabledFeatures, ResourceLocation, rl};
    use mcrs_minecraft_text::Text;
    use std::net::TcpListener;
    use tokio::sync::oneshot;

    fn runtime() -> Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    }

    fn client_app(
        runtime: &Runtime,
    ) -> (App, flume::Sender<ReceivedPacket>, Entity, OutboundReceiver) {
        let _guard = runtime.enter();
        let (raw, outgoing, inbound) = RawConnection::new_for_test_full(8);
        let mut app = App::new();
        app.add_message::<ConnectionEnded>();
        app.add_systems(Update, (receive_packets, flush).chain());
        add_packet_observers(&mut app);
        let entity = app
            .world_mut()
            .spawn((
                ClientConnection::new(raw, None, PacketDispatcher::clientbound()),
                ConnectionState::Game,
                Configuration::default(),
            ))
            .id();
        (app, inbound, entity, outgoing)
    }

    fn ended(app: &mut App) -> Vec<ConnectionEnd> {
        app.world_mut()
            .resource_mut::<bevy_ecs::message::Messages<ConnectionEnded>>()
            .drain()
            .map(|ended| ended.reason)
            .collect()
    }

    #[test]
    fn a_cancelled_join_ends_no_session() {
        let mut app = App::new();
        app.add_plugins(ClientNetworkPlugin {
            holds_vanilla_pack: false,
            play: None,
            account: None,
        });
        let (failed, joined) = oneshot::channel();
        let join = app
            .world_mut()
            .spawn((
                ClientSession,
                PendingJoin {
                    joined,
                    view_distance: 2,
                },
            ))
            .id();
        drop(failed);
        app.world_mut().write_message(CancelJoin);
        app.update();
        app.update();
        assert!(app.world().get_entity(join).is_err());
        assert!(ended(&mut app).is_empty());
    }

    #[test]
    fn a_closed_connection_ends_the_session() {
        let runtime = runtime();
        let (mut app, inbound, _, _outgoing) = client_app(&runtime);
        app.update();
        assert!(ended(&mut app).is_empty());
        drop(inbound);
        app.update();
        assert!(matches!(ended(&mut app)[..], [ConnectionEnd::Lost(_)]));
    }

    #[test]
    fn a_disconnect_packet_ends_the_session() {
        let runtime = runtime();
        let (mut app, inbound, entity, _outgoing) = client_app(&runtime);
        deliver(
            &runtime,
            &inbound,
            &ClientboundDisconnect {
                reason: raw_text(&<Text>::text("the server is restarting"))
                    .expect("the text encodes"),
            },
        );
        app.update();
        assert!(matches!(ended(&mut app)[..], [ConnectionEnd::Kicked(_)]));
        assert!(app.world().get_entity(entity).is_err());
    }

    #[test]
    fn a_configuration_disconnect_packet_kicks_the_client() {
        let runtime = runtime();
        let (mut app, inbound, _, _outgoing) = client_app(&runtime);
        let mut state = app.world_mut().query::<&mut ConnectionState>();
        *state.single_mut(app.world_mut()).unwrap() = ConnectionState::Configuration;
        deliver(
            &runtime,
            &inbound,
            &ConfigurationDisconnect {
                reason: raw_text(&<Text>::text("the server is restarting"))
                    .expect("the text encodes"),
            },
        );
        app.update();
        assert!(matches!(ended(&mut app)[..], [ConnectionEnd::Kicked(_)]));
    }

    #[test]
    fn a_disconnect_packet_in_the_first_configuration_kicks_the_client() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut app = App::new();
        app.add_plugins(ClientNetworkPlugin {
            holds_vanilla_pack: false,
            play: None,
            account: None,
        });
        app.world_mut().write_message(JoinRequest {
            server: listener.local_addr().unwrap(),
            username: "Steve".to_owned(),
            profile_id: None,
            view_distance: 8,
        });
        app.update();
        let session = app
            .world_mut()
            .query_filtered::<Entity, With<PendingJoin>>()
            .single(app.world())
            .unwrap();
        let mut server = Server::log_in(&listener).unwrap();
        server
            .send(&ConfigurationDisconnect {
                reason: raw_text(&<Text>::text("You are banned")).expect("the text encodes"),
            })
            .unwrap();
        let end = app
            .world_mut()
            .entity_mut(session)
            .take::<PendingJoin>()
            .unwrap()
            .joined
            .blocking_recv()
            .unwrap()
            .err()
            .unwrap();
        assert!(
            matches!(&end, ConnectionEnd::Kicked(reason) if *reason == Text::text("You are banned")),
            "the client shows the reason of the server: {end:?}"
        );
    }

    fn body<P: Encode>(packet: &P) -> Bytes {
        let mut body = Vec::new();
        packet.encode(&mut body).unwrap();
        body.into()
    }

    fn deliver_frame(
        runtime: &Runtime,
        inbound: &flume::Sender<ReceivedPacket>,
        id: i32,
        payload: Bytes,
    ) {
        runtime
            .block_on(inbound.send_async(ReceivedPacket {
                timestamp: Instant::now(),
                id,
                payload,
                verdict: None,
                sources: 1,
            }))
            .unwrap();
    }

    fn deliver<P: Encode + Packet>(
        runtime: &Runtime,
        inbound: &flume::Sender<ReceivedPacket>,
        packet: &P,
    ) {
        deliver_frame(runtime, inbound, P::ID, body(packet));
    }

    const PROBE_NAME: &str = "minecraft:test_probe";

    fn probe_data(entries: &[&'static str]) -> ClientboundRegistryData<'static> {
        ClientboundRegistryData {
            registry: ResourceLocation::read(PROBE_NAME).unwrap(),
            entries: entries
                .iter()
                .map(|entry| Entry {
                    id: ResourceLocation::read(entry).unwrap(),
                    data: None,
                })
                .collect(),
        }
    }

    fn probe_tags(tag: &'static str, members: &[i32]) -> ClientboundUpdateTags<'static> {
        ClientboundUpdateTags {
            registries: vec![RegistryTags {
                registry: ResourceLocation::read(PROBE_NAME).unwrap(),
                tags: vec![TagGroup {
                    name: ResourceLocation::read(tag).unwrap(),
                    entries: members.iter().copied().map(VarInt).collect(),
                }],
            }],
        }
    }

    #[derive(Resource, Default)]
    struct Handed {
        configurations: Vec<Configuration>,
        keep_alive_read_in: Vec<ConnectionState>,
    }

    fn accept_registries(
        event: On<RegistriesReceived>,
        mut handed: ResMut<Handed>,
        mut commands: Commands,
    ) {
        handed.configurations.push(event.configuration.clone());
        finish_configuration(commands.reborrow(), event.entity);
    }

    fn record_keep_alive(
        event: On<Received<GameKeepAlive>>,
        states: Query<&ConnectionState>,
        mut handed: ResMut<Handed>,
    ) {
        if let Ok(state) = states.get(event.entity) {
            handed.keep_alive_read_in.push(*state);
        }
    }

    struct Harness {
        app: App,
        inbound: flume::Sender<ReceivedPacket>,
        outgoing: OutboundReceiver,
        entity: Entity,
    }

    impl Harness {
        fn new(runtime: &Runtime, state: ConnectionState) -> Self {
            let _guard = runtime.enter();
            let (raw, outgoing, inbound) = RawConnection::new_for_test_full(8);
            let mut app = App::new();
            app.add_message::<ConnectionEnded>();
            app.init_resource::<Handed>();
            app.add_systems(Update, (receive_packets, flush).chain());
            add_packet_observers(&mut app);
            app.add_observer(accept_registries);
            app.add_observer(record_keep_alive);
            let entity = app
                .world_mut()
                .spawn((
                    ClientConnection::new(raw, None, PacketDispatcher::clientbound()),
                    state,
                    Configuration::default(),
                ))
                .id();
            Harness {
                app,
                inbound,
                outgoing,
                entity,
            }
        }

        fn configuring(runtime: &Runtime) -> Self {
            Harness::new(runtime, ConnectionState::Configuration)
        }

        fn playing(runtime: &Runtime) -> Self {
            Harness::new(runtime, ConnectionState::Game)
        }

        fn deliver<P: Encode + Packet>(&self, runtime: &Runtime, packet: &P) {
            deliver(runtime, &self.inbound, packet);
        }

        fn sent(&mut self) -> Vec<mcrs_minecraft_protocol::frame::PacketFrame> {
            let mut decoder = PacketDecoder::new();
            while let Ok(blob) = self.outgoing.try_recv() {
                decoder.queue_bytes(BytesMut::from(&blob[..]));
            }
            std::iter::from_fn(|| {
                decoder
                    .try_next_packet(CompressionThreshold::default())
                    .unwrap()
            })
            .collect()
        }

        fn sent_ids(&mut self) -> Vec<i32> {
            self.sent().iter().map(|frame| frame.id).collect()
        }

        fn state(&self) -> ConnectionState {
            *self
                .app
                .world()
                .get::<ConnectionState>(self.entity)
                .unwrap()
        }

        fn dropped(&self) -> bool {
            self.app.world().get_entity(self.entity).is_err()
        }

        fn handed(&self) -> &Handed {
            self.app.world().resource::<Handed>()
        }
    }

    #[test]
    fn the_end_of_configuration_hands_over_what_the_server_sent_in_order() {
        let runtime = runtime();
        let mut client = Harness::configuring(&runtime);
        let first = probe_data(&["minecraft:zeta", "minecraft:alpha"]);
        let second = probe_data(&["minecraft:beta"]);
        let old_tags = probe_tags("minecraft:old", &[0]);
        let new_tags = probe_tags("minecraft:t", &[2, 0]);
        client.deliver(&runtime, &first);
        client.deliver(&runtime, &second);
        client.deliver(&runtime, &old_tags);
        client.deliver(&runtime, &new_tags);
        client.deliver(&runtime, &ClientboundFinishConfiguration);
        client.app.update();

        assert_eq!(
            client.handed().configurations,
            [Configuration {
                registry_data: vec![body(&first), body(&second)],
                tags: vec![body(&old_tags), body(&new_tags)],
                enabled_features: None,
                vanilla_known: false,
            }]
        );
        assert_eq!(client.state(), ConnectionState::Game);
        assert_eq!(client.sent_ids(), [ServerboundFinishConfiguration::ID]);
    }

    #[test]
    fn a_configuration_packet_that_does_not_decode_drops_the_connection() {
        let runtime = runtime();
        for id in [
            ClientboundRegistryData::ID,
            ClientboundUpdateEnabledFeatures::ID,
        ] {
            let mut client = Harness::configuring(&runtime);
            deliver_frame(&runtime, &client.inbound, id, Bytes::from_static(&[0xff]));
            client.app.update();
            assert!(client.dropped(), "packet {id}");
        }
    }

    #[test]
    fn the_vanilla_pack_is_accepted_only_by_a_client_that_holds_it() {
        use mcrs_minecraft_protocol::configuration::ServerboundSelectKnownPacks;

        let runtime = runtime();
        let vanilla = || KnownPack::core(VERSION.id);
        let other = KnownPack::core("an-older-snapshot");
        let answer = |holds: bool, offered: Vec<KnownPack<'static>>| {
            let mut client = Harness::configuring(&runtime);
            if holds {
                client.app.insert_resource(HoldsVanillaPack);
            }
            client.deliver(
                &runtime,
                &ClientboundSelectKnownPacks {
                    known_packs: offered,
                },
            );
            client.deliver(&runtime, &ClientboundFinishConfiguration);
            client.app.update();
            let sent = client.sent();
            assert_eq!(sent[0].id, ServerboundSelectKnownPacks::ID);
            let answered = ServerboundSelectKnownPacks::decode(&mut &sent[0].body[..])
                .unwrap()
                .known_packs
                .len();
            (answered, client.handed().configurations[0].vanilla_known)
        };

        assert_eq!(answer(false, vec![vanilla()]), (0, false));
        assert_eq!(answer(true, vec![vanilla()]), (1, true));
        assert_eq!(answer(true, vec![other]), (0, false));
    }

    #[test]
    fn a_frame_behind_the_finish_is_read_once_the_finish_is_answered() {
        let runtime = runtime();
        let mut client = Harness::configuring(&runtime);
        client.deliver(&runtime, &probe_data(&["minecraft:a"]));
        client.deliver(&runtime, &ClientboundFinishConfiguration);
        client.deliver(
            &runtime,
            &GameKeepAlive(mcrs_minecraft_protocol::common::KeepAlive { payload: 7 }),
        );
        client.app.update();
        client.app.update();

        assert_eq!(client.handed().keep_alive_read_in, [ConnectionState::Game]);
    }

    #[test]
    fn a_state_change_inside_a_bundle_drops_the_connection() {
        let runtime = runtime();
        let mut client = Harness::playing(&runtime);
        client.deliver(&runtime, &ClientboundBundleDelimiter);
        client.deliver(&runtime, &ClientboundStartConfiguration);
        client.deliver(&runtime, &ClientboundBundleDelimiter);
        client.app.update();

        assert!(client.dropped());
    }

    #[test]
    fn re_entering_configuration_acknowledges_and_collects_afresh() {
        let runtime = runtime();
        let mut client = Harness::configuring(&runtime);
        client.deliver(&runtime, &probe_data(&["minecraft:a"]));
        client.deliver(&runtime, &ClientboundFinishConfiguration);
        client.app.update();
        client.sent_ids();

        client.deliver(&runtime, &ClientboundStartConfiguration);
        client.app.update();
        assert_eq!(client.state(), ConnectionState::Configuration);
        assert_eq!(
            client.sent_ids(),
            [ServerboundConfigurationAcknowledged::ID]
        );

        let again = probe_data(&["minecraft:c"]);
        client.deliver(&runtime, &again);
        client.deliver(&runtime, &ClientboundFinishConfiguration);
        client.app.update();
        assert_eq!(
            client.handed().configurations[1].registry_data,
            [body(&again)]
        );
        assert_eq!(client.state(), ConnectionState::Game);
    }

    #[test]
    fn a_configuration_carries_the_last_enabled_features_that_it_received() {
        let runtime = runtime();
        let mut client = Harness::configuring(&runtime);
        let first = ClientboundUpdateEnabledFeatures {
            features: vec![EnabledFeatures::VANILLA, rl!("minecraft:bundle")],
        };
        let second = ClientboundUpdateEnabledFeatures {
            features: vec![rl!("minecraft:trade_rebalance")],
        };
        client.deliver(&runtime, &first);
        client.deliver(&runtime, &second);
        client.deliver(&runtime, &ClientboundFinishConfiguration);
        client.app.update();
        assert_eq!(
            client.handed().configurations[0].enabled_features,
            Some(
                [rl!("minecraft:trade_rebalance").to_buf()]
                    .into_iter()
                    .collect()
            )
        );

        client.deliver(&runtime, &ClientboundStartConfiguration);
        client.app.update();
        client.deliver(&runtime, &ClientboundFinishConfiguration);
        client.app.update();
        assert_eq!(client.handed().configurations[1].enabled_features, None);
    }
}
