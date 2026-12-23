use core::fmt;

use mcrs_molang::{Diagnostic, Warning};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DiagnosticKind {
    ContentError,
    LoadError,
    LoadWarning,
    Unsupported,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FieldProblem {
    Molang(Diagnostic),
    MolangWarning(Warning),
    InvalidField {
        field: &'static str,
        expected: &'static str,
    },
    InvalidElement {
        field: &'static str,
        expected: &'static str,
    },
    InvalidBone,
    InvalidState,
    InvalidVector,
    InvalidKeyframeTime,
    InvalidCurvePoint {
        point: String,
    },
    InvalidVariableName,
    KeyframeWithoutValue,
    VariableWithoutInput,
    RelativeTo,
    UnknownInitialState,
    UnknownState {
        state: String,
    },
    UnknownShortName,
    UnknownAnimation {
        identifier: String,
    },
    ControllerCycle,
    ControllersTooDeep {
        entity: String,
        limit: usize,
    },
    TooManyPlayEntries {
        entity: String,
        limit: usize,
    },
    UnknownRenderController,
    LayerColor,
    LayerWithoutGeometry,
    TooManyPartPatterns {
        limit: usize,
    },
    EmptyArray {
        array: String,
    },
    UnknownArrayElement {
        array: String,
        element: String,
    },
    ArrayTooLong {
        array: String,
        limit: usize,
    },
}

impl FieldProblem {
    #[must_use]
    pub const fn kind(&self) -> DiagnosticKind {
        match self {
            Self::Molang(_)
            | Self::LayerWithoutGeometry
            | Self::EmptyArray { .. }
            | Self::UnknownArrayElement { .. }
            | Self::ArrayTooLong { .. } => DiagnosticKind::LoadError,
            Self::MolangWarning(_) => DiagnosticKind::LoadWarning,
            Self::RelativeTo | Self::LayerColor | Self::TooManyPartPatterns { .. } => {
                DiagnosticKind::Unsupported
            }
            Self::InvalidField { .. }
            | Self::InvalidElement { .. }
            | Self::InvalidBone
            | Self::InvalidState
            | Self::InvalidVector
            | Self::InvalidKeyframeTime
            | Self::InvalidCurvePoint { .. }
            | Self::InvalidVariableName
            | Self::KeyframeWithoutValue
            | Self::VariableWithoutInput
            | Self::UnknownInitialState
            | Self::UnknownState { .. }
            | Self::UnknownShortName
            | Self::UnknownAnimation { .. }
            | Self::ControllerCycle
            | Self::ControllersTooDeep { .. }
            | Self::TooManyPlayEntries { .. }
            | Self::UnknownRenderController => DiagnosticKind::ContentError,
        }
    }
}

impl fmt::Display for FieldProblem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Molang(error) => error.fmt(formatter),
            Self::MolangWarning(warning) => {
                write!(formatter, "{:?} `{}`", warning.kind, warning.name)
            }
            Self::InvalidField { field, expected } => {
                write!(formatter, "`{field}` is not {expected}")
            }
            Self::InvalidElement { field, expected } => {
                write!(formatter, "an element of `{field}` is not {expected}")
            }
            Self::InvalidBone => formatter.write_str("a bone is not an object"),
            Self::InvalidState => formatter.write_str("a state is not an object"),
            Self::InvalidVector => formatter
                .write_str("a value is not a number, an expression or an array of one or three"),
            Self::InvalidKeyframeTime => {
                formatter.write_str("a keyframe time is not a number of seconds")
            }
            Self::InvalidCurvePoint { point } => write!(
                formatter,
                "the curve point `{point}` is not a pair of valid numbers"
            ),
            Self::InvalidVariableName => formatter.write_str("the key does not name a variable"),
            Self::KeyframeWithoutValue => {
                formatter.write_str("a keyframe object has no `pre` and no `post`")
            }
            Self::VariableWithoutInput => formatter.write_str("a variable has no `input`"),
            Self::RelativeTo => formatter.write_str("`relative_to` other than `rotation: entity`"),
            Self::UnknownInitialState => formatter.write_str("the initial state does not exist"),
            Self::UnknownState { state } => write!(
                formatter,
                "a transition names the state `{state}`, which does not exist"
            ),
            Self::UnknownShortName => formatter.write_str("the short name is not in `animations`"),
            Self::UnknownAnimation { identifier } => write!(
                formatter,
                "no clip or controller has this identifier: {identifier}"
            ),
            Self::ControllerCycle => {
                formatter.write_str("a controller names a controller that contains it")
            }
            Self::ControllersTooDeep { entity, limit } => write!(
                formatter,
                "the client entity `{entity}` nests controllers deeper than {limit}; the client ignores the entries below"
            ),
            Self::TooManyPlayEntries { entity, limit } => write!(
                formatter,
                "the client entity `{entity}` has more than {limit} play entries and controller instances; the client ignores the rest"
            ),
            Self::UnknownRenderController => {
                formatter.write_str("no render controller has this identifier")
            }
            Self::LayerColor => formatter
                .write_str("the layer is not drawn, because the client does not apply its `color`"),
            Self::LayerWithoutGeometry => formatter.write_str("the layer has no geometry"),
            Self::TooManyPartPatterns { limit } => write!(
                formatter,
                "only the first {limit} `part_visibility` patterns apply"
            ),
            Self::EmptyArray { array } => write!(formatter, "`{array}` has no elements"),
            Self::UnknownArrayElement { array, element } => write!(
                formatter,
                "`{array}` names `{element}`, which the client entity does not have"
            ),
            Self::ArrayTooLong { array, limit } => {
                write!(formatter, "`{array}` expands to more than {limit} elements")
            }
        }
    }
}
