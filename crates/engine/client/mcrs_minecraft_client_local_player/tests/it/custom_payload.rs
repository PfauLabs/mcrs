use bevy::prelude::*;
use mcrs_minecraft_client_session::{CustomPayload, CustomPayloadAppExt, CustomPayloadChannel};
use mcrs_minecraft_client_session_fixtures::receive;
use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::common::{Brand, ClientboundPayload, ClientboundRawPayload};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundCustomPayload;
use mcrs_minecraft_resource::{ResourceLocation, rl};
use mcrs_minecraft_wire::Bounded;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Alpha(u16);

impl CustomPayloadChannel for Alpha {
    const CHANNEL: ResourceLocation<'static> = rl!("example:alpha");
    type Error = &'static str;

    fn decode(data: &[u8]) -> Result<Self, Self::Error> {
        let bytes: [u8; 2] = data.try_into().map_err(|_| "expected two bytes")?;
        Ok(Self(u16::from_be_bytes(bytes)))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Beta(Vec<u8>);

impl CustomPayloadChannel for Beta {
    const CHANNEL: ResourceLocation<'static> = rl!("example:beta");
    type Error = &'static str;

    fn decode(data: &[u8]) -> Result<Self, Self::Error> {
        if data.is_empty() {
            return Err("expected non-empty bytes");
        }
        Ok(Self(data.to_vec()))
    }
}

#[derive(Resource, Default)]
struct Collected {
    alphas: Vec<CustomPayload<Alpha>>,
    betas: Vec<CustomPayload<Beta>>,
}

fn collect_alpha(
    mut reader: MessageReader<CustomPayload<Alpha>>,
    mut collected: ResMut<Collected>,
) {
    collected.alphas.extend(reader.read().cloned());
}

fn collect_beta(mut reader: MessageReader<CustomPayload<Beta>>, mut collected: ResMut<Collected>) {
    collected.betas.extend(reader.read().cloned());
}

fn raw_packet<'a>(
    channel: ResourceLocation<'static>,
    bytes: &'a [u8],
) -> ClientboundCustomPayload<'a> {
    ClientboundCustomPayload(ClientboundPayload::Raw(ClientboundRawPayload {
        channel,
        data: Bounded(RawBytes(bytes)),
    }))
}

#[test]
fn registered_channels_dispatch_only_their_own_valid_payloads() {
    let mut app = App::new();
    app.init_resource::<Collected>()
        .register_custom_payload::<Alpha>()
        .register_custom_payload::<Alpha>()
        .register_custom_payload::<Beta>()
        .add_systems(Update, (collect_alpha, collect_beta));

    let conn_a = app.world_mut().spawn_empty().id();
    let conn_b = app.world_mut().spawn_empty().id();

    receive(&mut app, conn_a, &raw_packet(Alpha::CHANNEL, &[0x01, 0x02])).unwrap();
    receive(&mut app, conn_b, &raw_packet(Beta::CHANNEL, &[9, 8, 7])).unwrap();
    receive(
        &mut app,
        conn_a,
        &raw_packet(rl!("example:unregistered"), &[1, 2, 3]),
    )
    .unwrap();
    receive(
        &mut app,
        conn_a,
        &ClientboundCustomPayload(ClientboundPayload::Brand(Brand { brand: "vanilla" })),
    )
    .unwrap();
    receive(&mut app, conn_a, &raw_packet(Alpha::CHANNEL, &[0x01])).unwrap();
    receive(&mut app, conn_b, &raw_packet(Beta::CHANNEL, &[])).unwrap();

    app.update();

    let collected = app.world().resource::<Collected>();
    assert_eq!(
        collected.alphas,
        vec![CustomPayload {
            connection: conn_a,
            payload: Alpha(0x0102),
        }]
    );
    assert_eq!(
        collected.betas,
        vec![CustomPayload {
            connection: conn_b,
            payload: Beta(vec![9, 8, 7]),
        }]
    );
}
