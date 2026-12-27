use bevy_ecs::schedule::ScheduleLabel;

use bevy_ecs::entity::{Entity, EntityIndexMap, EntityIndexSet};
use bevy_ecs::message::Messages;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Local, Query, Res, ResMut};
use bevy_ecs::world::World;

#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub struct OutboundFlush;

#[derive(Resource, Default)]
pub struct BridgeFrames {
    pub(crate) shared: SharedFrames<Transform>,
    pub(crate) open: Vec<OpenFrames>,
}

impl BridgeFrames {
    #[must_use]
    pub fn size(&self) -> SharedFramesSize {
        self.shared.size()
    }
}

#[derive(Resource, Default)]
pub struct PendingConnections {
    pub(crate) connections: Vec<Entity>,
    pub(crate) visiting: EntityIndexSet,
    pub(crate) leaving: EntityIndexSet,
    pub(crate) waiting: EntityIndexMap<PacketKey>,
    pub(crate) ended_sources: Vec<PacketKey>,
    pub(crate) rows: RowForms,
    pub(crate) scratch: DispatchScratch,
    pub(crate) scenery: Vec<(PlayerSession, SceneryReport)>,
    pub batches: CrowdBatches,
}

pub(crate) struct OpenFrames {
    pub(crate) forms: PlannedForms<Transform>,
    pub(crate) task: WakingTask<MadeFrames<Transform>>,
}

impl PendingConnections {
    pub fn take_scenery(&mut self) -> Option<Vec<(PlayerSession, SceneryReport)>> {
        (!self.scenery.is_empty()).then(|| mem::take(&mut self.scenery))
    }

    fn list(&mut self, connection: Entity, queue: &OutboundQueue) {
        if !queue.has_unplanned() {
            self.connections.push(connection);
        }
    }

    fn report(&mut self, session: PlayerSession, report: SceneryReport) {
        if let SceneryReport::Held { place, bytes } = report
            && let Some((
                last,
                SceneryReport::Held {
                    place: held,
                    bytes: sum,
                },
            )) = self.scenery.last_mut()
            && (*last, *held) == (session, place)
        {
            *sum = sum.saturating_add(bytes);
        } else {
            self.scenery.push((session, report));
        }
    }
}

pub(crate) fn release_scenery(
    mut releases: ResMut<Messages<SceneryRelease>>,
    anchors: Res<SessionAnchors>,
    sessions: Query<&SessionConnection>,
    mut queues: Query<&mut OutboundQueue>,
    mut pending: ResMut<PendingConnections>,
) {
    for SceneryRelease {
        session,
        join,
        part,
    } in releases.drain()
    {
        let connection = anchors
            .get(session)
            .and_then(|anchor| sessions.get(anchor).ok())
            .map(SessionConnection::entity);
        if let Some(connection) = connection
            && let Ok(mut queue) = queues.get_mut(connection)
        {
            pending.list(connection, &queue);
            queue.release(join, part);
        }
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
use mcrs_minecraft_engine_connection::{BridgeTelemetry, PacketKind, WakingTask};
use mcrs_minecraft_item_registries::registry_names::ListedNames;
use mcrs_minecraft_network::{MadeFrames, PacketKey, PlannedForms, SharedFrames, SharedFramesSize};
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::frame::{PacketLife, Subjects};
use mcrs_minecraft_protocol::{Encode, Packet, WritePacket, write_raw_record, write_record};
use mcrs_minecraft_protocol_translation::{Introduction, Transform};
use std::iter::Peekable;
use std::mem;
use std::slice;
use tracing::{debug, warn};

use crate::bridge_queue::OutboundQueue;
use crate::crowd_batches::{CrowdBatches, RowForms};
use crate::dispatch::DispatchScratch;
use crate::equal_packets::{EqualPackets, KeptRuns};
use crate::held_scenery::{SceneryKind, SceneryRelease, SceneryReport};
use crate::payload_text::{Encoding, PacketBuffer, Texts};
use crate::queued_packet::{PacketRun, QueuedPacket, encode_once, payload_kind};
use crate::session::SessionConnection;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_session::{
    Place, PlayerSession, Session, SessionAnchors, SessionPlacement,
};

const MAX_RUN_BYTES: usize = 64 * 1024;

#[derive(Default)]
pub struct OutboundScratch {
    recipients: Vec<Recipient>,
    buffer: PacketBuffer,
    run: RunBuffer,
    equal: EqualPackets,
    kept: KeptRuns,
    text: [Vec<u8>; 3],
}

type Recipient = (PlayerSession, Entity);

type PlacedSessions<'w, 's> = Query<
    'w,
    's,
    (
        &'static Session,
        &'static mut SessionPlacement,
        Option<&'static SessionConnection>,
    ),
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
    let mut texts = Texts {
        names: &names,
        scratch: text,
    };
    let mut messages = messages.drain().peekable();
    while let Some(mut msg) = messages.next() {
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
        let kind = SceneryKind::of(&msg.data);
        let continues = !rest.is_empty()
            && messages
                .peek()
                .is_some_and(|next| continues_run(&msg, next));
        let encoding = texts.list(&mut msg.data);
        let packet = match msg.data {
            PacketPayload::OwnEntityState(packet) | PacketPayload::Scenery { packet, .. } => {
                let source = RunSource {
                    target: &msg.target,
                    kind,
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
                    || {
                        QueuedPacket::unencoded(PacketPayload::OwnEntityState(
                            equal.first_equal(packet),
                        ))
                    },
                    QueuedPacket::Run,
                ))
            }
            payload if rest.is_empty() && encoding == Encoding::AtWrite => {
                Ok(QueuedPacket::unencoded(payload))
            }
            _ if continues => match run.encode(msg, &mut messages, &mut texts, &mut telemetry) {
                Some(run) => Ok(QueuedPacket::Run(run)),
                None => continue,
            },
            payload => encode_once(buffer, payload, &mut texts, &mut telemetry),
        };
        let packet = match packet {
            Ok(packet) => packet,
            Err(error) => {
                warn!("an outbound packet did not encode: {error:#}");
                continue;
            }
        };
        for &recipient in rest {
            push_to_connection(
                queues.reborrow(),
                &mut telemetry,
                &mut pending,
                recipient,
                packet.clone(),
                kind,
            );
        }
        push_to_connection(
            queues.reborrow(),
            &mut telemetry,
            &mut pending,
            last,
            packet,
            kind,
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
    recipients: &mut Vec<Recipient>,
) -> u64 {
    let disconnects = matches!(msg.data, PacketPayload::Disconnect { .. });
    let reached = |session: PlayerSession,
                   placement: &SessionPlacement,
                   connection: Option<&SessionConnection>| {
        let connection = connection?.entity();
        let in_play = placement.place().attached().is_some()
            && states.get(connection).ok() == Some(&ConnectionState::Game);
        (disconnects || in_play).then_some((session, connection))
    };
    let named = match &msg.target {
        PacketTarget::SinglePlayer(session) => slice::from_ref(session),
        PacketTarget::PlayerSet(set) => set.as_slice(),
        PacketTarget::AllInDim(dim) => {
            recipients.extend(
                sessions
                    .iter()
                    .filter(|(_, placement, _)| {
                        let place = placement.place();
                        place.in_world() && place.dim() == Some(*dim)
                    })
                    .filter_map(|(&Session(session), placement, connection)| {
                        reached(session, placement, connection)
                    }),
            );
            return 0;
        }
        PacketTarget::AllPlayers => {
            recipients.extend(sessions.iter().filter_map(
                |(&Session(session), placement, connection)| {
                    reached(session, placement, connection)
                },
            ));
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
            && let Ok((_, mut placement, connection)) = sessions.get_mut(anchor)
        {
            if let (PacketPayload::PlayerLogin(_), Place::Joining(dim)) =
                (&msg.data, placement.place())
            {
                placement.set(Place::InDim(dim));
            }
            if let Some(recipient) = reached(session, &placement, connection) {
                recipients.push(recipient);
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
                | PacketPayload::PlayerChat(_)
        )
}

#[derive(Clone, Copy)]
struct RunSource<'a> {
    target: &'a PacketTarget,
    kind: Option<SceneryKind>,
}

impl RunSource<'_> {
    fn packet_of<'m>(&self, message: &'m OutboundPlayerPacket) -> Option<&'m Bytes> {
        let (PacketPayload::OwnEntityState(packet) | PacketPayload::Scenery { packet, .. }) =
            &message.data
        else {
            return None;
        };
        let continues =
            message.target == *self.target && SceneryKind::of(&message.data) == self.kind;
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
        texts: &mut Texts<'_>,
        telemetry: &mut BridgeTelemetry,
    ) -> Option<PacketRun> {
        let kind = payload_kind(&first.data);
        let mut count = 0u32;
        let mut next = Some(first);
        while let Some(mut message) = next {
            next = if self.0.len() < MAX_RUN_BYTES {
                messages.next_if(|next| continues_run(&message, next))
            } else {
                None
            };
            telemetry.outbound_messages_consumed_total = telemetry
                .outbound_messages_consumed_total
                .saturating_add(u64::from(next.is_some()));
            texts.list(&mut message.data);
            match texts.write_packet(self, message.data) {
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

fn push_to_connection(
    mut queues: Query<'_, '_, &mut OutboundQueue>,
    telemetry: &mut BridgeTelemetry,
    pending: &mut PendingConnections,
    (session, connection): Recipient,
    packet: QueuedPacket,
    kind: Option<SceneryKind>,
) {
    let Ok(mut queue) = queues.get_mut(connection) else {
        telemetry.outbound_undelivered_total = telemetry
            .outbound_undelivered_total
            .saturating_add(packet.count() as u64);
        return;
    };
    if let Some(place) = kind.and_then(|kind| queue.place_of(kind)) {
        let bytes = packet.byte_len(&pending.batches);
        pending.report(session, SceneryReport::Held { place, bytes });
        queue.hold_scenery(place, packet, bytes);
        if queue.is_scenery_full() {
            pending.list(connection, &queue);
            queue.release_all();
        }
        return;
    }
    pending.list(connection, &queue);
    if matches!(packet, QueuedPacket::Disconnect { .. }) {
        pending.leaving.insert(connection);
    }
    if packet.begins_level() {
        let join = queue.begin_join();
        pending.report(session, SceneryReport::Joined { join });
    }
    queue.push_queued(packet);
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
