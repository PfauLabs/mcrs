use crate::received::{Trigger, Triggers};
use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_protocol::table::{Decoded, Table, Visit};
use mcrs_minecraft_protocol::{BodyError, ConnectionState, EndpointProfile, Packet, PacketSide};
use mcrs_minecraft_text::Text;
use std::fmt::Display;
use std::iter;
use tracing::trace;

pub(crate) type Check =
    fn(i32, &mut &[u8], &mut Triggers) -> Result<Decoded<<Triggers as Visit>::Output>, BodyError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefusedPackets {
    pub state: ConnectionState,
    pub login_profile: Option<&'static EndpointProfile>,
    pub packet: &'static str,
    pub count: u64,
}

#[derive(Debug)]
pub(crate) struct TableCounts {
    table: &'static Table,
    check: Check,
    login_profile: Option<&'static EndpointProfile>,
    failures: Box<[u64]>,
    unknown: u64,
}

impl TableCounts {
    pub(crate) fn new(table: &'static Table, check: Check) -> Self {
        Self {
            table,
            check,
            login_profile: None,
            failures: vec![0; table.names.len()].into_boxed_slice(),
            unknown: 0,
        }
    }

    pub(crate) fn of_login(
        profile: &'static EndpointProfile,
        table: &'static Table,
        check: Check,
    ) -> Self {
        Self {
            login_profile: Some(profile),
            ..Self::new(table, check)
        }
    }

    pub(crate) fn serves(&self, profile: &EndpointProfile, state: ConnectionState) -> bool {
        self.table.state == state && self.login_profile.is_none_or(|own| own == profile)
    }

    pub(crate) fn refused(&self) -> impl Iterator<Item = RefusedPackets> {
        iter::zip(
            self.table.names.iter().copied(),
            self.failures.iter().copied(),
        )
        .chain([("unknown", self.unknown)])
        .filter(|&(_, count)| count > 0)
        .map(|(packet, count)| RefusedPackets {
            state: self.table.state,
            login_profile: self.login_profile,
            packet,
            count,
        })
    }

    pub(crate) fn check(
        &self,
        id: i32,
        body: &[u8],
        nbt_budget: Budget,
    ) -> Result<Option<Trigger>, Fault> {
        let mut r = body;
        match (self.check)(id, &mut r, &mut Triggers { nbt_budget }) {
            Ok(Decoded::Packet(checked)) if r.is_empty() => checked
                .map(Some)
                .map_err(|error| self.undecodable(id, error)),
            Ok(Decoded::NotImplemented(name)) => {
                trace!(
                    "inbound packet: {:?} {name} has no structure",
                    self.table.state
                );
                Ok(None)
            }
            Ok(Decoded::Unknown(id)) => Err(Fault::unknown(id)),
            Ok(Decoded::Packet(_)) => {
                let packet = packet_type(self.table.side, self.name(id));
                let protocol = protocol_id(self.table.state);
                let extra = r.len();
                Err(Fault {
                    row: Some(id),
                    cause: format!(
                        "{DECODER_EXCEPTION}: java.io.IOException: Packet {protocol}/{packet} was larger than I expected, found {extra} bytes extra whilst reading packet {packet}"
                    ),
                    detail: format!("{}: {extra} bytes left over", self.name(id)),
                })
            }
            Err(body) => Err(self.undecodable(id, body.error)),
        }
    }

    pub(crate) fn undecodable(&self, id: i32, error: impl Display) -> Fault {
        Fault {
            row: Some(id),
            cause: decode_failure(self.table.side, self.name(id)),
            detail: format!("{}: {error:#}", self.name(id)),
        }
    }

    pub(crate) fn fail(&mut self, fault: Fault) -> Malformed {
        let Fault { row, cause, detail } = fault;
        let count = match row {
            None => Some(&mut self.unknown),
            Some(id) => usize::try_from(id)
                .ok()
                .and_then(|row| self.failures.get_mut(row)),
        };
        let first = count.is_some_and(|count| {
            *count += 1;
            *count == 1
        });
        Malformed {
            cause,
            log: first.then(|| format!("inbound packet: {:?} {detail}", self.table.state)),
        }
    }

    pub(crate) fn name(&self, id: i32) -> &'static str {
        usize::try_from(id)
            .ok()
            .and_then(|row| self.table.names.get(row))
            .copied()
            .unwrap_or_default()
    }
}

fn packet_type(side: PacketSide, name: &str) -> String {
    let side = match side {
        PacketSide::Clientbound => "clientbound",
        PacketSide::Serverbound => "serverbound",
    };
    format!("{side}/minecraft:{name}")
}

fn decode_failure(side: PacketSide, name: &str) -> String {
    format!(
        "{DECODER_EXCEPTION}: Failed to decode packet '{}'",
        packet_type(side, name)
    )
}

pub(crate) const DECODER_EXCEPTION: &str = "io.netty.handler.codec.DecoderException";

fn protocol_id(state: ConnectionState) -> &'static str {
    match state {
        ConnectionState::Handshaking => "handshake",
        ConnectionState::Status => "status",
        ConnectionState::Login => "login",
        ConnectionState::Configuration => "configuration",
        ConnectionState::Game => "play",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    row: Option<i32>,
    cause: String,
    detail: String,
}

impl Fault {
    pub(crate) fn unknown(id: i32) -> Self {
        Self {
            row: None,
            cause: format!("{DECODER_EXCEPTION}: Received unknown packet id {id}"),
            detail: format!("unknown id {id}"),
        }
    }

    pub(crate) fn uncounted(self) -> Malformed {
        Malformed {
            cause: self.cause,
            log: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Malformed {
    pub cause: String,
    pub log: Option<String>,
}

impl Malformed {
    #[must_use]
    pub fn undecodable<P: Packet>() -> Self {
        Self {
            cause: decode_failure(P::SIDE, P::NAME),
            log: None,
        }
    }

    pub fn reason(&self) -> Text {
        Text::translate(
            "disconnect.genericReason",
            [Text::plain(format!("Internal Exception: {}", self.cause))],
        )
    }
}
