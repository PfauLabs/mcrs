use mcrs_minecraft_environment_attribute::{Argument, AttributeValue};
use mcrs_minecraft_environment_modifier::Operation;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TraceKind {
    BaseValue,
    Timeline,
}

impl TraceKind {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            TraceKind::BaseValue => "Base value",
            TraceKind::Timeline => "Timeline",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TraceModifier {
    pub operation: Operation,
    pub argument: Argument,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TraceRow {
    pub kind: TraceKind,
    pub index: Option<usize>,
    pub modifier: Option<TraceModifier>,
    pub value: AttributeValue,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AttributeTrace {
    pub rows: Vec<TraceRow>,
    pub value: AttributeValue,
}
