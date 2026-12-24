use crate::received::{Trigger, Triggers};
use mcrs_minecraft_protocol::table::{Decoded, Table};
use mcrs_minecraft_protocol::{ConnectionState, EndpointProfile, PacketSide};
use mcrs_minecraft_text::Text;
use tracing::trace;

pub(crate) type Check =
    fn(i32, &mut &[u8], &mut Triggers) -> mcrs_minecraft_protocol::Result<Decoded<Trigger>>;

#[derive(Debug)]
pub struct TableCounts {
    pub(crate) table: &'static Table,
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

    pub fn failures(&self, row: usize) -> u64 {
        self.failures.get(row).copied().unwrap_or(0)
    }

    pub fn failures_total(&self) -> u64 {
        self.failures.iter().sum()
    }

    pub fn unknown(&self) -> u64 {
        self.unknown
    }

    pub fn record(&mut self, id: i32, body: &[u8]) -> Result<Option<Trigger>, Malformed> {
        let mut r = body;
        let (row, cause, detail) = match (self.check)(id, &mut r, &mut Triggers) {
            Ok(Decoded::Packet(trigger)) if r.is_empty() => return Ok(Some(trigger)),
            Ok(Decoded::NotImplemented(name)) => {
                trace!(
                    "inbound packet: {:?} {name} has no structure",
                    self.table.state
                );
                return Ok(None);
            }
            Ok(Decoded::Unknown(id)) => (
                None,
                format!("{DECODER_EXCEPTION}: Received unknown packet id {id}"),
                format!("unknown id {id}"),
            ),
            Ok(Decoded::Packet(_)) => {
                let packet = packet_type(self.table, id);
                let protocol = protocol_id(self.table.state);
                let extra = r.len();
                (
                    Some(id),
                    format!(
                        "{DECODER_EXCEPTION}: java.io.IOException: Packet {protocol}/{packet} was larger than I expected, found {extra} bytes extra whilst reading packet {packet}"
                    ),
                    format!("{}: {extra} bytes left over", self.name(id)),
                )
            }
            Err(error) => (
                Some(id),
                decode_failure(self.table, id),
                format!("{}: {error:#}", self.name(id)),
            ),
        };
        Err(self.fail(row, cause, detail))
    }

    pub(crate) fn fail(&mut self, row: Option<i32>, cause: String, detail: String) -> Malformed {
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
        packet_name(self.table, id)
    }
}

fn packet_name(table: &Table, id: i32) -> &'static str {
    usize::try_from(id)
        .ok()
        .and_then(|row| table.names.get(row))
        .copied()
        .unwrap_or_default()
}

fn packet_type(table: &Table, id: i32) -> String {
    let side = match table.side {
        PacketSide::Clientbound => "clientbound",
        PacketSide::Serverbound => "serverbound",
    };
    format!("{side}/minecraft:{}", packet_name(table, id))
}

pub(crate) fn decode_failure(table: &Table, id: i32) -> String {
    format!(
        "{DECODER_EXCEPTION}: Failed to decode packet '{}'",
        packet_type(table, id)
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
pub struct Malformed {
    pub cause: String,
    pub log: Option<String>,
}

impl Malformed {
    #[must_use]
    pub fn undecodable(table: &Table, id: i32) -> Self {
        Self {
            cause: decode_failure(table, id),
            log: None,
        }
    }

    pub fn reason(&self) -> Text {
        Text::translate(
            "disconnect.genericReason",
            [Text::text(format!("Internal Exception: {}", self.cause))],
        )
    }
}
