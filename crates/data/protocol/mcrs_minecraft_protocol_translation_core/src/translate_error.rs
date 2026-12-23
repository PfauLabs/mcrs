use core::fmt;

use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_stack_wire::WireError;
use mcrs_minecraft_protocol::TruncatedRecord;
use mcrs_minecraft_protocol::frame::FaultKind;

use crate::schema::Domain;

pub const MALFORMED: TranslateError = TranslateError::Malformed(Malformed::Body);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TranslateError {
    Malformed(Malformed),
    Unsupported,
    MissingMapping { domain: Domain, id: u32 },
    Budget(BudgetKind),
    InvalidState,
    Internal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Malformed {
    UnknownPacket(i32),
    Stack,
    Body,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BudgetKind {
    Input,
    Output,
    Frames,
    FrameBody,
    Nesting,
}

impl fmt::Display for TranslateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(Malformed::UnknownPacket(id)) => {
                write!(f, "packet id {id} is not in the table of the state")
            }
            Self::Malformed(Malformed::Stack) => f.write_str("the item stack does not decode"),
            Self::Malformed(Malformed::Body) => f.write_str("the packet body does not decode"),
            Self::Unsupported => f.write_str("no rule translates this packet"),
            Self::MissingMapping { domain, id } => {
                write!(f, "id {id} of {domain:?} has no target id")
            }
            Self::Budget(kind) => write!(f, "the {kind:?} budget is spent"),
            Self::InvalidState => f.write_str("the packet is not valid in this state"),
            Self::Internal => f.write_str("a translation table is broken"),
        }
    }
}

impl core::error::Error for TranslateError {}

impl From<TranslateError> for FaultKind {
    fn from(error: TranslateError) -> Self {
        match error {
            TranslateError::Malformed(_) => Self::Malformed,
            TranslateError::Unsupported => Self::Unsupported,
            TranslateError::MissingMapping { .. } => Self::MissingMapping,
            TranslateError::Budget(_) => Self::Budget,
            TranslateError::InvalidState => Self::InvalidState,
            TranslateError::Internal => Self::Internal,
        }
    }
}

impl From<WireError> for TranslateError {
    fn from(error: WireError) -> Self {
        match error {
            WireError::QuotaExceeded => Self::Budget(BudgetKind::Input),
            WireError::TooDeep => Self::Budget(BudgetKind::Nesting),
            _ => Self::Malformed(Malformed::Stack),
        }
    }
}

impl From<TruncatedRecord> for TranslateError {
    fn from(_: TruncatedRecord) -> Self {
        Self::Internal
    }
}

impl From<mcrs_minecraft_protocol::Error> for TranslateError {
    fn from(_: mcrs_minecraft_protocol::Error) -> Self {
        MALFORMED
    }
}

impl From<ShapeError> for TranslateError {
    fn from(error: ShapeError) -> Self {
        match error {
            ShapeError::TooDeep => Self::Budget(BudgetKind::Nesting),
            _ => Self::Malformed(Malformed::Stack),
        }
    }
}
