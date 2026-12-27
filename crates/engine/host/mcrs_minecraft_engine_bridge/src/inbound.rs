use std::mem;

use bevy_ecs::change_detection::Mut;
use bevy_ecs::entity::Entity;
use bevy_ecs::system::{Commands, Local, Populated, Query, Res, ResMut};
use bevy_tasks::ComputeTaskPool;
use bytes::Bytes;
use mcrs_minecraft_engine_bus::DisconnectCause;
use mcrs_minecraft_engine_connection::{
    InboundPacketRate, InboundRateLimit, ReadStop, ServerSideConnection,
};
use mcrs_minecraft_engine_packet_events::{Fault, Malformed, PacketDispatcher, Trigger};
use mcrs_minecraft_engine_session::{Place, PlayerSession, Session, SessionPlacement};
use mcrs_minecraft_engine_shared::InboundPlayerPacket;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_move_validate::{Disconnect, Verdict};
use mcrs_minecraft_numeric::kept_capacity;
use mcrs_minecraft_protocol::{ConnectionState, EndpointProfile};
use mcrs_minecraft_text::Text;

use crate::dim_inputs::DimInputs;
use crate::dispatch::{ROUND, in_rounds, lane_count, share};
use crate::session::HostAnchorRef;

const PACKETS_PER_PASS: usize = 256;

const READ_WORK: usize = 2;

type Sessions<'w, 's> = Query<'w, 's, (&'static Session, &'static SessionPlacement)>;

#[derive(Default)]
pub struct InboundLane {
    outcomes: Vec<Outcome>,
    peak: usize,
}

enum Outcome {
    Arrived(Arrival),
    Ended(End),
}

struct Arrival {
    trigger: Trigger,
    data: Bytes,
    routed: Option<RoutedPacket>,
}

struct RoutedPacket {
    dim: Entity,
    packet: InboundPlayerPacket,
}

enum End {
    Stopped(ReadStop),
    Malformed(Fault),
    IllegalMove(Disconnect),
}

struct Visit<'w> {
    entity: Entity,
    conn: Mut<'w, ServerSideConnection>,
    rate: Mut<'w, InboundPacketRate>,
    anchor: Option<HostAnchorRef>,
    outcomes: usize,
}

struct Reader<'a, 'w, 's> {
    sessions: &'a Sessions<'w, 's>,
    dispatcher: &'a PacketDispatcher,
    rate_limit: InboundRateLimit,
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "allocates only when a client is disconnected or a packet is rejected: the translated disconnect text, the malformed packet cause and the connection calls into the network crate that build the refusal"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(17))]
pub fn bridge_inbound(
    mut conns: Populated<(
        Entity,
        &mut ServerSideConnection,
        &mut InboundPacketRate,
        Option<&HostAnchorRef>,
        &ConnectionState,
    )>,
    rate_limit: Option<Res<InboundRateLimit>>,
    mut commands: Commands,
    sessions: Sessions,
    mut dim_inputs: ResMut<DimInputs>,
    mut dispatcher: ResMut<PacketDispatcher>,
    mut lanes: Local<Vec<InboundLane>>,
) {
    let rate_limit = rate_limit.as_deref().copied().unwrap_or_default();
    let pool = ComputeTaskPool::try_get().map(|pool| &**pool);
    lanes.resize_with(lane_count(pool), InboundLane::default);
    let visits = conns
        .iter_mut()
        .filter(|(.., state)| **state == ConnectionState::Game)
        .map(|(entity, conn, rate, anchor, _)| Visit {
            entity,
            conn,
            rate,
            anchor: anchor.copied(),
            outcomes: 0,
        });
    in_rounds::<ROUND, _>(visits, |round| {
        let reader = Reader {
            sessions: &sessions,
            dispatcher: &dispatcher,
            rate_limit,
        };
        share(
            pool,
            round,
            &mut lanes,
            |_| READ_WORK,
            |visit, lane| reader.visit(visit, &mut lane.outcomes),
        );
        for lane in &mut lanes {
            lane.peak = lane.peak.max(lane.outcomes.len());
        }
        let mut outcomes = lanes.iter_mut().flat_map(|lane| lane.outcomes.drain(..));
        for visit in round.iter_mut().flatten() {
            for outcome in outcomes.by_ref().take(visit.outcomes) {
                match outcome {
                    Outcome::Arrived(arrival) => {
                        arrival.apply(visit.entity, commands.reborrow(), &mut dim_inputs);
                    }
                    Outcome::Ended(end) => {
                        end.apply(visit, commands.reborrow(), &mut dispatcher);
                    }
                }
            }
        }
    });
    for InboundLane { outcomes, peak } in &mut lanes {
        outcomes.shrink_to(kept_capacity(mem::take(peak), outcomes.capacity()));
    }
}

impl Reader<'_, '_, '_> {
    fn visit(&self, visit: &mut Visit<'_>, outcomes: &mut Vec<Outcome>) {
        if !visit.conn.raw.has_input() {
            return;
        }
        let before = outcomes.len();
        if let Err(end) = self.read(visit, outcomes) {
            outcomes.push(Outcome::Ended(end));
        }
        visit.outcomes = outcomes.len().saturating_sub(before);
    }

    fn read(&self, visit: &mut Visit<'_>, outcomes: &mut Vec<Outcome>) -> Result<(), End> {
        let placed = visit
            .anchor
            .and_then(|HostAnchorRef(anchor)| self.sessions.get(anchor).ok())
            .map(|(&Session(session), placement)| (session, placement.place()));
        if let Some((_, Place::Preparing(_) | Place::Joining(_))) = placed {
            let end = visit.conn.raw.reader_end();
            return end.map_or(Ok(()), |end| Err(End::Stopped(ReadStop::Ended(end))));
        }
        for _ in 0..PACKETS_PER_PASS {
            let read = visit.conn.read(&mut visit.rate, self.rate_limit);
            let Some(received) = read.map_err(End::Stopped)? else {
                break;
            };
            let id = received.id;
            let trigger = self
                .dispatcher
                .check(
                    EndpointProfile::NATIVE,
                    ConnectionState::Game,
                    id,
                    &received.payload,
                )
                .map_err(End::Malformed)?;
            match received.verdict {
                Some(Verdict::Drop) => continue,
                Some(Verdict::Disconnect(refused)) => return Err(End::IllegalMove(refused)),
                Some(Verdict::Forward) | None => {}
            }
            if let Some(trigger) = trigger {
                outcomes.push(Outcome::Arrived(Arrival {
                    trigger,
                    data: received.payload.clone(),
                    routed: routed_dim(placed).map(|(session, dim)| RoutedPacket {
                        dim,
                        packet: InboundPlayerPacket {
                            session,
                            id,
                            data: received.payload,
                            trigger,
                            arrival: received.timestamp,
                        },
                    }),
                }));
            }
            if self.dispatcher.ends_state(ConnectionState::Game, id) {
                break;
            }
        }
        Ok(())
    }
}

fn routed_dim(placed: Option<(PlayerSession, Place)>) -> Option<(PlayerSession, Entity)> {
    match placed {
        Some((session, Place::InDim(dim))) => Some((session, dim)),
        _ => None,
    }
}

impl Arrival {
    fn apply(self, connection: Entity, commands: Commands<'_, '_>, dim_inputs: &mut DimInputs) {
        self.trigger.raise(commands, connection, self.data);
        if let Some(RoutedPacket { dim, packet }) = self.routed {
            dim_inputs.send_serverbound(dim, packet);
        }
    }
}

impl End {
    fn apply(
        self,
        visit: &mut Visit<'_>,
        mut commands: Commands<'_, '_>,
        dispatcher: &mut PacketDispatcher,
    ) {
        let connection = commands.entity(visit.entity);
        let conn = &mut visit.conn;
        match self {
            Self::Stopped(stop) => conn.stop(connection, stop),
            Self::Malformed(fault) => {
                let malformed =
                    dispatcher.count(EndpointProfile::NATIVE, ConnectionState::Game, fault);
                conn.reject(connection, &malformed);
            }
            Self::IllegalMove(refused) => match refused.translation_key() {
                Some(key) => conn.kick(
                    connection,
                    DisconnectCause::IllegalMove,
                    &Text::translate(key, []),
                    &NoNames,
                ),
                None => conn.reject(
                    connection,
                    &Malformed {
                        cause: refused.to_string(),
                        log: None,
                    },
                ),
            },
        }
    }
}
