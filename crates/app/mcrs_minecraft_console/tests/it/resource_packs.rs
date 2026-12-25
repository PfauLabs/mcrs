use std::sync::mpsc::channel;

use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::system::{Commands, Query};
use mcrs_minecraft_engine_access::BanList;
use mcrs_minecraft_engine_bus::{
    DisconnectCause, OutboundPlayerPacket, PacketPayload, PacketTarget, to_target,
};
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_connection::server_side_connection_event::{
    OfferResourcePacks, ResourcePackAnswered,
};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_probe_trace::{ConnectionState, Observed, Scenario};
use mcrs_minecraft_protocol::common::{ResourcePackPush, ResourcePackStatus};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundResourcePackPush;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_text::Text;

use crate::embedded_server::EmbeddedServer;

const AT_JOIN: Uuid = Uuid::from_u128(1);
const IN_PLAY: Uuid = Uuid::from_u128(2);

const SCENARIO: &str = r#"{
    "resource_packs": {"loader": "load", "decliner": "decline", "failer": "fail"},
    "steps": [
        {"id": "declines", "join": "decliner"},
        {"id": "fails", "join": "failer"},
        {"id": "leaves", "leave": "failer"},
        {"id": "loads", "join": "loader"},
        {"id": "asks", "command": {"client": "loader", "line": "pack"}}
    ]
}"#;

fn pack(id: Uuid) -> ResourcePackPush {
    ResourcePackPush {
        id,
        url: "https://example.com/pack.zip".to_owned(),
        hash: String::new().into(),
        required: true,
        prompt: None,
    }
}

fn refusal() -> Text {
    Text::text("The pack is required")
}

fn refuse_a_decline(
    event: On<ResourcePackAnswered>,
    mut connections: Query<&mut ServerSideConnection>,
    mut commands: Commands,
) {
    if event.status == ResourcePackStatus::Declined
        && let Ok(mut connection) = connections.get_mut(event.entity)
    {
        let entity = commands.entity(event.entity);
        connection.kick(entity, DisconnectCause::RefusedByPlugin, refusal());
    }
}

fn push_in_play(
    _: On<Received<ServerboundChatCommand<'static>>>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    let push = PacketPayload::ResourcePackPush(ClientboundResourcePackPush(pack(IN_PLAY)));
    packets.write(to_target(PacketTarget::AllPlayers, push));
}

#[test]
fn rpo_srv_001_the_probe_loads_declines_and_fails_an_offer_and_the_plugin_decides() {
    use ResourcePackStatus::{Accepted, Declined, Downloaded, FailedDownload, SuccessfullyLoaded};
    let scenario: Scenario = serde_json::from_str(SCENARIO).unwrap();
    let (sender, answers) = channel();
    let server = EmbeddedServer::start_with(&scenario.target, BanList::default(), |app| {
        app.add_observer(|mut offer: On<OfferResourcePacks>| {
            offer.packs.push(pack(AT_JOIN).into());
        })
        .add_observer(refuse_a_decline)
        .add_observer(push_in_play)
        .add_observer(
            move |event: On<ResourcePackAnswered>, profiles: Query<&GameProfile>| {
                let name = profiles.get(event.entity).unwrap().username.clone();
                sender.send((name, event.id, event.status)).unwrap();
            },
        );
    });
    let trace = server.run(&scenario, None);
    server.stop();

    let joins: Vec<Observed> = trace
        .unwrap()
        .steps
        .into_iter()
        .filter(|step| ["declines", "fails", "loads"].contains(&step.id.as_str()))
        .map(|step| step.observed)
        .collect();
    let refused = Observed::Refused {
        state: ConnectionState::Configuration,
        reason: Some(refusal()),
    };
    assert_eq!(joins, [refused, Observed::Joined, Observed::Joined]);

    let expected = [
        ("decliner", AT_JOIN, Declined),
        ("failer", AT_JOIN, Accepted),
        ("failer", AT_JOIN, FailedDownload),
        ("loader", AT_JOIN, Accepted),
        ("loader", AT_JOIN, Downloaded),
        ("loader", AT_JOIN, SuccessfullyLoaded),
        ("loader", IN_PLAY, Accepted),
        ("loader", IN_PLAY, Downloaded),
        ("loader", IN_PLAY, SuccessfullyLoaded),
    ]
    .map(|(name, id, status)| (name.to_owned(), id, status));
    assert_eq!(answers.try_iter().collect::<Vec<_>>(), expected);
}
