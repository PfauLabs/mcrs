use bevy_ecs::schedule::ScheduleLabel;

use bevy_ecs::entity::{Entity, EntityIndexSet};
use bevy_ecs::message::Messages;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Local, Query, Res, ResMut};
use bevy_ecs::world::World;

#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub struct OutboundFlush;

pub type BridgeFrames = SharedFrames<Transform>;

#[derive(Resource, Default)]
pub struct PendingConnections {
    pub(crate) connections: Vec<Entity>,
    pub(crate) visiting: EntityIndexSet,
    pub(crate) leaving: EntityIndexSet,
    pub(crate) scenery: Vec<UnreportedScenery>,
    pub batches: CrowdBatches,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneryReport {
    pub session: PlayerSession,
    pub place: SceneryPlace,
    pub bytes: usize,
}

pub fn report_scenery(world: &mut World, send: impl Fn(&mut World, SceneryReport)) {
    let Some(mut pending) = world.get_resource_mut::<PendingConnections>() else {
        return;
    };
    let mut unreported = mem::take(&mut pending.scenery);
    for UnreportedScenery { connection, place } in unreported.drain(..) {
        let bytes = world
            .get_mut::<OutboundQueue>(connection)
            .map_or(0, |mut queue| queue.scenery.report(place));
        let session = world
            .get::<HostAnchorRef>(connection)
            .and_then(|anchor| world.get::<Session>(anchor.0));
        if let (Some(&Session(session)), true) = (session, bytes > 0) {
            let report = SceneryReport {
                session,
                place,
                bytes,
            };
            send(world, report);
        }
    }
    if let Some(mut pending) = world.get_resource_mut::<PendingConnections>() {
        pending.scenery = unreported;
    }
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::exclusive_system,
        reason = "runs the outbound flush schedule, which needs the whole world"
    )
)]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::ungated_system,
        reason = "the flush schedule must run at the end of every fixed tick, because its own systems decide what to write"
    )
)]
pub fn run_outbound_flush(world: &mut World) {
    world.run_schedule(OutboundFlush);
}

use bytes::{Bytes, BytesMut};
use mcrs_minecraft_engine_connection::{BridgeTelemetry, PacketKind};
use mcrs_minecraft_item_registries::registry_names::ListedNames;
use mcrs_minecraft_network::SharedFrames;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::common::{
    ClientboundPayload, ClientboundRawPayload, MAX_CLIENTBOUND_PAYLOAD,
};
use mcrs_minecraft_protocol::frame::{PacketLife, Subjects};
use mcrs_minecraft_protocol::{
    Bounded, Decode, Encode, ErrorKind, Packet, RawBytes, VarInt, WritePacket, write_raw_record,
    write_record,
};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundCustomPayload, ClientboundMapItemData,
};
use mcrs_minecraft_protocol_translation::{Introduction, Transform};
use std::borrow::Cow;
use std::iter::Peekable;
use std::mem;
use std::slice;
use tracing::{debug, warn};

use crate::bridge_queue::{EncodedPacket, OutboundQueue, PacketRun, QueuedPacket, payload_kind};
use crate::crowd_batches::CrowdBatches;
use crate::equal_packets::{EqualPackets, KeptRuns};
use crate::held_scenery::{Reported, UnreportedScenery};
use crate::listed_payload::list_payload;
use crate::player_chat_index::encode_body;
use crate::session::{HostAnchorRef, SessionConnection};
use mcrs_minecraft_engine_bus::{
    OutboundPlayerPacket, PacketPayload, PacketTarget, SceneryGrant, SceneryPlace,
};
use mcrs_minecraft_engine_session::{
    Place, PlayerSession, Session, SessionAnchors, SessionPlacement,
};

const MAX_RUN_BYTES: usize = 64 * 1024;

#[derive(Default)]
pub struct OutboundScratch {
    recipients: Vec<Entity>,
    buffer: PacketBuffer,
    run: RunBuffer,
    equal: EqualPackets,
    kept: KeptRuns,
    text: Vec<u8>,
}

type PlacedSessions<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut SessionPlacement,
        Option<&'static SessionConnection>,
    ),
    With<Session>,
>;

pub fn bridge_outbound(
    mut messages: ResMut<Messages<OutboundPlayerPacket>>,
    anchors: Res<SessionAnchors>,
    mut sessions: PlacedSessions,
    states: Query<&ConnectionState>,
    mut queues: Query<&mut OutboundQueue>,
    mut telemetry: ResMut<BridgeTelemetry>,
    mut pending: ResMut<PendingConnections>,
    mut scratch: Local<OutboundScratch>,
    listed: ListedNames,
) {
    let OutboundScratch {
        recipients,
        buffer,
        run,
        equal,
        kept,
        text,
    } = &mut *scratch;
    let names = listed.get();
    let mut messages = messages
        .drain()
        .map(|mut message| {
            if let Some(names) = &names {
                list_payload(&mut message.data, names, text);
            }
            message
        })
        .peekable();
    while let Some(msg) = messages.next() {
        telemetry.outbound_messages_consumed_total += 1;
        recipients.clear();
        let missed = resolve_recipients(&msg, &anchors, sessions.reborrow(), &states, recipients);
        if missed > 0 {
            telemetry.outbound_undelivered_total =
                telemetry.outbound_undelivered_total.saturating_add(missed);
        }
        let Some((&last, rest)) = recipients.split_last() else {
            continue;
        };
        if let PacketPayload::SceneryGrant(grant) = msg.data {
            for &connection in &*recipients {
                grant_scenery(queues.reborrow(), &mut pending, connection, grant);
            }
            continue;
        }
        let place = scenery_place(&msg.data);
        let continues = !rest.is_empty()
            && messages
                .peek()
                .is_some_and(|next| continues_run(&msg, next));
        let packet = match msg.data {
            PacketPayload::OwnEntityState(packet) | PacketPayload::Scenery { packet, .. } => {
                let source = RunSource {
                    target: &msg.target,
                    place,
                };
                let introduction = run.introduce(&packet, source, &mut messages, kept);
                let more = introduction
                    .as_ref()
                    .map_or(0, |run| u64::from(run.count.saturating_sub(1)));
                if more > 0 {
                    telemetry.outbound_messages_consumed_total = telemetry
                        .outbound_messages_consumed_total
                        .saturating_add(more);
                    telemetry.outbound_undelivered_total = telemetry
                        .outbound_undelivered_total
                        .saturating_add(more.saturating_mul(missed));
                }
                Ok(introduction.map_or_else(
                    || PacketPayload::OwnEntityState(equal.first_equal(packet)).into(),
                    QueuedPacket::Run,
                ))
            }
            payload if rest.is_empty() => Ok(QueuedPacket::from(payload)),
            _ if continues => match run.encode(msg, &mut messages, &mut telemetry) {
                Some(run) => Ok(QueuedPacket::Run(run)),
                None => continue,
            },
            payload => encode_once(buffer, payload, &mut telemetry),
        };
        let packet = match packet {
            Ok(packet) => packet,
            Err(error) => {
                warn!("an outbound packet did not encode: {error:#}");
                continue;
            }
        };
        if let Some(place) = place {
            for &connection in &*recipients {
                hold_scenery(
                    queues.reborrow(),
                    &mut telemetry,
                    &mut pending,
                    UnreportedScenery { connection, place },
                    packet.clone(),
                );
            }
            continue;
        }
        for &connection in rest {
            push_to_connection(
                queues.reborrow(),
                &mut telemetry,
                &mut pending,
                connection,
                packet.clone(),
            );
        }
        push_to_connection(
            queues.reborrow(),
            &mut telemetry,
            &mut pending,
            last,
            packet,
        );
    }
    equal.clear();
    kept.end_flush();
}

fn resolve_recipients(
    msg: &OutboundPlayerPacket,
    anchors: &SessionAnchors,
    mut sessions: PlacedSessions,
    states: &Query<&ConnectionState>,
    recipients: &mut Vec<Entity>,
) -> u64 {
    let disconnects = matches!(msg.data, PacketPayload::Disconnect { .. });
    let reached = |placement: &SessionPlacement, connection: Option<&SessionConnection>| {
        let connection = connection?.entity();
        let in_play = placement.place().attached().is_some()
            && states.get(connection).ok() == Some(&ConnectionState::Game);
        (disconnects || in_play).then_some(connection)
    };
    let named = match &msg.target {
        PacketTarget::SinglePlayer(session) => slice::from_ref(session),
        PacketTarget::PlayerSet(set) => set.as_slice(),
        PacketTarget::AllInDim(dim) => {
            recipients.extend(
                sessions
                    .iter()
                    .filter(|(placement, _)| {
                        let place = placement.place();
                        place.in_world() && place.dim() == Some(*dim)
                    })
                    .filter_map(|(placement, connection)| reached(placement, connection)),
            );
            return 0;
        }
        PacketTarget::AllPlayers => {
            recipients.extend(
                sessions
                    .iter()
                    .filter_map(|(placement, connection)| reached(placement, connection)),
            );
            return 0;
        }
    };
    let mut missed = 0u64;
    for &session in named {
        if session == PlayerSession::SERVER {
            continue;
        }
        let mut place = None;
        if let Some(anchor) = anchors.get(session)
            && let Ok((mut placement, connection)) = sessions.get_mut(anchor)
        {
            if let (PacketPayload::PlayerLogin(_), Place::Joining(dim)) =
                (&msg.data, placement.place())
            {
                placement.set(Place::InDim(dim));
            }
            if let Some(connection) = reached(&placement, connection) {
                recipients.push(connection);
                continue;
            }
            place = Some(placement.place());
        }
        missed = missed.saturating_add(1);
        debug!(?session, ?place, "a packet for a player was dropped");
    }
    missed
}

fn continues_run(first: &OutboundPlayerPacket, next: &OutboundPlayerPacket) -> bool {
    matches!(
        first.target,
        PacketTarget::AllPlayers | PacketTarget::AllInDim(_)
    ) && mem::discriminant(&first.data) == mem::discriminant(&next.data)
        && first.target == next.target
        && !matches!(
            first.data,
            PacketPayload::Disconnect { .. }
                | PacketPayload::ChunkLoad { .. }
                | PacketPayload::Commands { .. }
                | PacketPayload::PlayerInfo(_)
                | PacketPayload::Replication(_)
                | PacketPayload::Crowd(_)
                | PacketPayload::OwnEntityState(_)
                | PacketPayload::Scenery { .. }
                | PacketPayload::SceneryGrant(_)
                | PacketPayload::PlayerChat(_)
        )
}

#[derive(Clone, Copy)]
struct RunSource<'a> {
    target: &'a PacketTarget,
    place: Option<SceneryPlace>,
}

fn scenery_place(data: &PacketPayload) -> Option<SceneryPlace> {
    match data {
        PacketPayload::OwnEntityState(packet) | PacketPayload::Scenery { packet, .. }
            if is_map_data(packet) =>
        {
            Some(SceneryPlace::AfterView)
        }
        PacketPayload::Scenery { column, .. } => Some(SceneryPlace::Column(*column)),
        _ => None,
    }
}

fn is_map_data(mut packet: &[u8]) -> bool {
    VarInt::decode(&mut packet).is_ok_and(|VarInt(id)| id == ClientboundMapItemData::ID)
}

impl RunSource<'_> {
    fn packet_of<'m>(&self, message: &'m OutboundPlayerPacket) -> Option<&'m Bytes> {
        let (PacketPayload::OwnEntityState(packet) | PacketPayload::Scenery { packet, .. }) =
            &message.data
        else {
            return None;
        };
        let continues =
            message.target == *self.target && scenery_place(&message.data) == self.place;
        continues.then_some(packet)
    }
}

#[derive(Default)]
struct RunBuffer(BytesMut);

impl RunBuffer {
    fn encode(
        &mut self,
        first: OutboundPlayerPacket,
        messages: &mut Peekable<impl Iterator<Item = OutboundPlayerPacket>>,
        telemetry: &mut BridgeTelemetry,
    ) -> Option<PacketRun> {
        let kind = payload_kind(&first.data);
        let mut count = 0u32;
        let mut next = Some(first);
        while let Some(message) = next {
            next = if self.0.len() < MAX_RUN_BYTES {
                messages.next_if(|next| continues_run(&message, next))
            } else {
                None
            };
            telemetry.outbound_messages_consumed_total = telemetry
                .outbound_messages_consumed_total
                .saturating_add(u64::from(next.is_some()));
            match write_payload(self, message.data) {
                Ok(()) => {
                    count = count.saturating_add(1);
                    telemetry.encode_calls_total = telemetry.encode_calls_total.saturating_add(1);
                }
                Err(error) => warn!("an outbound packet did not encode: {error:#}"),
            }
        }
        let records = Bytes::copy_from_slice(&self.0);
        self.0.clear();
        (count > 0).then_some(PacketRun {
            kind,
            count,
            subjects: Subjects::Any,
            life: PacketLife::Dispatch,
            records,
        })
    }

    fn introduce(
        &mut self,
        first: &[u8],
        source: RunSource<'_>,
        messages: &mut Peekable<impl Iterator<Item = OutboundPlayerPacket>>,
        kept: &mut KeptRuns,
    ) -> Option<PacketRun> {
        let mut introduction = Introduction::default();
        if !introduction.joins(first) {
            return None;
        }
        write_raw_record(&mut self.0, first).ok()?;
        let mut count = 1u32;
        while self.0.len() < MAX_RUN_BYTES
            && let Some(message) = messages.next_if(|next| {
                source
                    .packet_of(next)
                    .is_some_and(|packet| introduction.joins(packet))
            })
            && let Some(packet) = source.packet_of(&message)
            && write_raw_record(&mut self.0, packet).is_ok()
        {
            count = count.saturating_add(1);
        }
        let run = (count > 1).then(|| PacketRun {
            kind: PacketKind::Other,
            count,
            subjects: Subjects::Introduced,
            life: PacketLife::Held,
            records: kept.first_equal(&self.0),
        });
        self.0.clear();
        run
    }
}

impl WritePacket for RunBuffer {
    type Error = mcrs_minecraft_protocol::Error;

    fn write_packet_fallible<P>(&mut self, packet: &P) -> mcrs_minecraft_protocol::Result<()>
    where
        P: Encode + Packet,
    {
        write_record(&mut self.0, packet)
    }
}

fn encode_once(
    buffer: &mut PacketBuffer,
    payload: PacketPayload,
    telemetry: &mut BridgeTelemetry,
) -> mcrs_minecraft_protocol::Result<QueuedPacket> {
    let queued = QueuedPacket::from(payload);
    let QueuedPacket::Payload(payload) = queued else {
        return Ok(queued);
    };
    if let PacketPayload::PlayerChat(chat) = &payload {
        let body = encode_body(chat, &mut buffer.0)?;
        telemetry.encode_calls_total = telemetry.encode_calls_total.saturating_add(1);
        return Ok(QueuedPacket::PlayerChat(body));
    }
    let kind = payload_kind(&payload);
    buffer.0.clear();
    write_payload(buffer, payload)?;
    telemetry.encode_calls_total = telemetry.encode_calls_total.saturating_add(1);
    Ok(QueuedPacket::Encoded(EncodedPacket {
        kind,
        life: PacketLife::Dispatch,
        packet: Bytes::copy_from_slice(&buffer.0),
    }))
}

#[derive(Default)]
struct PacketBuffer(Vec<u8>);

impl WritePacket for PacketBuffer {
    type Error = mcrs_minecraft_protocol::Error;

    fn write_packet_fallible<P>(&mut self, packet: &P) -> mcrs_minecraft_protocol::Result<()>
    where
        P: Encode + Packet,
    {
        packet.encode_with_id(&mut self.0)
    }
}

fn hold_scenery(
    mut queues: Query<'_, '_, &mut OutboundQueue>,
    telemetry: &mut BridgeTelemetry,
    pending: &mut PendingConnections,
    held: UnreportedScenery,
    packet: QueuedPacket,
) {
    let Ok(mut queue) = queues.get_mut(held.connection) else {
        telemetry.outbound_undelivered_total = telemetry
            .outbound_undelivered_total
            .saturating_add(packet.count() as u64);
        return;
    };
    if queue.scenery.hold(held.place, packet) == Reported::Never {
        pending.scenery.push(held);
    }
}

fn grant_scenery(
    mut queues: Query<'_, '_, &mut OutboundQueue>,
    pending: &mut PendingConnections,
    connection: Entity,
    grant: SceneryGrant,
) {
    let Ok(mut queue) = queues.get_mut(connection) else {
        return;
    };
    if queue.is_empty() {
        pending.connections.push(connection);
    }
    let OutboundQueue {
        packets, scenery, ..
    } = &mut *queue;
    scenery.grant(grant, |packet| packets.push_back(packet));
}

fn push_to_connection(
    mut queues: Query<'_, '_, &mut OutboundQueue>,
    telemetry: &mut BridgeTelemetry,
    pending: &mut PendingConnections,
    connection: Entity,
    packet: QueuedPacket,
) {
    let Ok(mut queue) = queues.get_mut(connection) else {
        telemetry.outbound_undelivered_total = telemetry
            .outbound_undelivered_total
            .saturating_add(packet.count() as u64);
        return;
    };
    if queue.is_empty() {
        pending.connections.push(connection);
    }
    if matches!(packet, QueuedPacket::Disconnect { .. }) {
        pending.leaving.insert(connection);
    }
    if matches!(packet, QueuedPacket::Payload(PacketPayload::Respawn(_))) {
        let OutboundQueue {
            packets, scenery, ..
        } = &mut *queue;
        packets.extend(scenery.take_all());
    }
    queue.push_queued(packet);
}

pub(crate) fn write_payload<W: WritePacket>(
    sink: &mut W,
    data: PacketPayload,
) -> Result<(), W::Error>
where
    W::Error: From<mcrs_minecraft_protocol::Error>,
{
    match data {
        PacketPayload::LightUpdate(p) => sink.write_packet_fallible(&*p),
        PacketPayload::BlockUpdate(p) => sink.write_packet_fallible(&p),
        PacketPayload::SectionBlocksUpdate(p) => sink.write_packet_fallible(&p),
        PacketPayload::BlockEntityData(p) => sink.write_packet_fallible(&p),
        PacketPayload::BlockEvent(p) => sink.write_packet_fallible(&p),
        PacketPayload::LevelEvent(p) => sink.write_packet_fallible(&p),
        PacketPayload::BlockChangedAck(p) => sink.write_packet_fallible(&p),
        PacketPayload::BlockDestruction(p) => sink.write_packet_fallible(&p),
        PacketPayload::Disconnect { .. } => Err(mcrs_minecraft_protocol::Error::invalid(
            "a disconnect reached the encoder instead of its connection",
        )
        .into()),
        PacketPayload::ChunkUnload(p) => sink.write_packet_fallible(&p),
        PacketPayload::EntityPosSync(p) => sink.write_packet_fallible(&p),
        PacketPayload::GameEvent(p) => sink.write_packet_fallible(&p),
        PacketPayload::PlayerLookAt(p) => sink.write_packet_fallible(&p),
        PacketPayload::PlayerAbilities(p) => sink.write_packet_fallible(&p),
        PacketPayload::ChunkLoad { .. }
        | PacketPayload::Commands { .. }
        | PacketPayload::PlayerInfo(_)
        | PacketPayload::Replication(_)
        | PacketPayload::Crowd(_)
        | PacketPayload::OwnEntityState(_)
        | PacketPayload::Scenery { .. }
        | PacketPayload::SceneryGrant(_) => Err(mcrs_minecraft_protocol::Error::invalid(
            "a serialized packet reached the encoder",
        )
        .into()),
        PacketPayload::Ping(p) => sink.write_packet_fallible(&p),
        PacketPayload::ChunkBatchStart(p) => sink.write_packet_fallible(&p),
        PacketPayload::ChunkBatchFinished(p) => sink.write_packet_fallible(&p),
        PacketPayload::PlayerLogin(p) => sink.write_packet_fallible(&*p),
        PacketPayload::Respawn(p) => sink.write_packet_fallible(&*p),
        PacketPayload::OpLevelEntityEvent(p) => sink.write_packet_fallible(&p),
        PacketPayload::SetChunkCacheCenter(p) => sink.write_packet_fallible(&p),
        PacketPayload::SetChunkCacheRadius(p) => sink.write_packet_fallible(&p),
        PacketPayload::TabList(p) => sink.write_packet_fallible(&p),
        PacketPayload::PlayerPosition(p) => sink.write_packet_fallible(&p),
        PacketPayload::SystemChat(p) => sink.write_packet_fallible(&p),
        PacketPayload::PlayerChat(_) => Err(mcrs_minecraft_protocol::Error::invalid(
            "a player chat reached the encoder without its index",
        )
        .into()),
        PacketPayload::DisguisedChat(p) => sink.write_packet_fallible(&p),
        PacketPayload::CommandSuggestions(p) => sink.write_packet_fallible(&p),
        PacketPayload::SetTime(p) => sink.write_packet_fallible(&p),
        PacketPayload::ChangeDifficulty(p) => sink.write_packet_fallible(&p),
        PacketPayload::TickingState(p) => sink.write_packet_fallible(&p),
        PacketPayload::TickingStep(p) => sink.write_packet_fallible(&p),
        PacketPayload::SetHealth(p) => sink.write_packet_fallible(&p),
        PacketPayload::HurtAnimation(p) => sink.write_packet_fallible(&p),
        PacketPayload::PlayerCombatKill(p) => sink.write_packet_fallible(&p),
        PacketPayload::SetHeldSlot(p) => sink.write_packet_fallible(&p),
        PacketPayload::ContainerSetContent(p) => sink.write_packet_fallible(&p),
        PacketPayload::ContainerSetSlot(p) => sink.write_packet_fallible(&p),
        PacketPayload::SetCursorItem(p) => sink.write_packet_fallible(&p),
        PacketPayload::OpenScreen(p) => sink.write_packet_fallible(&p),
        PacketPayload::ContainerClose(p) => sink.write_packet_fallible(&p),
        PacketPayload::CustomPayload { channel, data } => {
            if data.len() > MAX_CLIENTBOUND_PAYLOAD {
                return Err(mcrs_minecraft_protocol::Error::from(ErrorKind::TooLong {
                    len: data.len(),
                    max: MAX_CLIENTBOUND_PAYLOAD,
                })
                .into());
            }
            let raw = RawBytes(data.as_ref());
            sink.write_packet_fallible(&ClientboundCustomPayload(ClientboundPayload::Raw(
                ClientboundRawPayload {
                    channel: channel.as_location(),
                    data: Bounded(Cow::Borrowed(&raw)),
                },
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::entity::Entity;
    use bevy_ecs::message::MessageRegistry;
    use bevy_ecs::system::{IntoSystem, System};
    use bevy_ecs::world::World;

    use crate::session::{HostAnchorRef, SessionBundle};
    use mcrs_minecraft_engine_bus::to_target;
    use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetTime;

    #[test]
    fn a_broadcast_reaches_only_connections_in_play() {
        let mut world = World::new();
        world.init_resource::<SessionAnchors>();
        MessageRegistry::register_message::<OutboundPlayerPacket>(&mut world);
        world.init_resource::<BridgeTelemetry>();
        world.init_resource::<PendingConnections>();
        let dim = world.spawn_empty().id();
        let states = [
            ConnectionState::Login,
            ConnectionState::Configuration,
            ConnectionState::Game,
        ];
        let connections: Vec<Entity> = states
            .iter()
            .zip(1..)
            .map(|(&state, session)| {
                let anchor = world
                    .spawn(SessionBundle::placed(
                        PlayerSession(session),
                        SessionPlacement::new(Place::InDim(dim)),
                    ))
                    .id();
                world
                    .spawn((OutboundQueue::default(), state, HostAnchorRef(anchor)))
                    .id()
            })
            .collect();

        let targets = [
            PacketTarget::AllPlayers,
            PacketTarget::AllInDim(dim),
            PacketTarget::PlayerSet((1..=3).map(PlayerSession).collect()),
        ];
        for target in targets {
            world
                .resource_mut::<Messages<OutboundPlayerPacket>>()
                .write(to_target(
                    target,
                    PacketPayload::SetTime(ClientboundSetTime {
                        game_time: 0,
                        clocks: Vec::new(),
                    }),
                ));
        }
        let mut system = IntoSystem::into_system(bridge_outbound);
        system.initialize(&mut world);
        let _ = system.run((), &mut world);
        system.apply_deferred(&mut world);

        let delivered: Vec<(ConnectionState, usize)> = states
            .iter()
            .zip(&connections)
            .map(|(&state, &connection)| {
                let queued = world.get::<OutboundQueue>(connection).unwrap().total_len();
                (state, queued)
            })
            .collect();
        assert_eq!(
            delivered,
            vec![
                (ConnectionState::Login, 0),
                (ConnectionState::Configuration, 0),
                (ConnectionState::Game, 3),
            ]
        );
    }
}
