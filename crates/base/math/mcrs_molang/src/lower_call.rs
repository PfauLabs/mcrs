use alloc::boxed::Box;
use alloc::format;
use alloc::vec::Vec;
use core::ops::ControlFlow;

use crate::diagnostic::{ErrorKind, Span, Warning, WarningKind};
use crate::ir::{Op, ValueId};
use crate::lowering::{Lowered, Lowering};
use crate::math::{BinaryFn, MathName, TernaryFn};
use crate::query::{Argument, QueryHost, Resolution, UseContext};
use crate::value::{Milestone, Rate, ValueType};

pub(crate) struct ArrayElements {
    raw: Vec<u64>,
    value_type: ValueType,
}

impl<H: QueryHost> Lowering<'_, H> {
    pub(crate) fn resolved_query(
        &mut self,
        name: &str,
        given: Option<&[Argument<'_>]>,
        path: &[Box<str>],
        span: Span,
    ) -> Lowered {
        let resolution = match self.host.resolve_query(name, given, self.milestone) {
            Ok(resolution) => resolution,
            Err(error) => return self.error(error.kind, span, error.message),
        };
        match resolution {
            Resolution::Bound(binding) => {
                if !path.is_empty() {
                    return self.error(
                        ErrorKind::StaticType,
                        span,
                        format!("`query.{name}` has no members"),
                    );
                }
                self.bound_query(binding, span)
            }
            Resolution::Unknown if self.host.use_context() == UseContext::Block => self.error(
                ErrorKind::UnknownQuery,
                span,
                format!("no query `query.{name}` in a block condition"),
            ),
            Resolution::Unknown | Resolution::OutOfContext => {
                let kind = if resolution == Resolution::Unknown {
                    WarningKind::UnknownQuery
                } else {
                    WarningKind::QueryOutOfContext
                };
                if !self
                    .warnings
                    .iter()
                    .any(|w| w.kind == kind && *w.name == *name)
                {
                    self.warnings.push(Warning {
                        kind,
                        span,
                        name: name.into(),
                    });
                }
                self.missing_value(span)
            }
        }
    }

    pub(crate) fn pure_query_check(
        &mut self,
        pure: PureQuery,
        name: &str,
        argument_count: usize,
        path: &[Box<str>],
        span: Span,
    ) -> ControlFlow<Lowered> {
        if self.milestone < Milestone::Two {
            return ControlFlow::Break(self.error(
                ErrorKind::Unsupported,
                span,
                format!("`query.{name}` belongs to a later milestone"),
            ));
        }
        if !pure.accepts(argument_count) {
            return ControlFlow::Break(self.error(
                ErrorKind::Arity,
                span,
                format!("`query.{name}` does not take {argument_count} arguments"),
            ));
        }
        if !path.is_empty() {
            return ControlFlow::Break(self.error(
                ErrorKind::StaticType,
                span,
                format!("`query.{name}` has no members"),
            ));
        }
        ControlFlow::Continue(())
    }

    pub(crate) fn pure_query_op(
        &mut self,
        pure: PureQuery,
        values: &[ValueId],
        span: Span,
    ) -> Lowered {
        let Some((&subject, rest)) = values.split_first() else {
            return self.poisoned_zero(span);
        };
        let id = match pure {
            PureQuery::InRange => match rest {
                [lo, hi] => self.emit(
                    Op::Ternary(TernaryFn::InRange, subject, *lo, *hi),
                    ValueType::Number,
                    span,
                ),
                _ => return self.poisoned_zero(span),
            },
            PureQuery::ApproxEq | PureQuery::All | PureQuery::Any => {
                let (test, join) = match pure {
                    PureQuery::ApproxEq => (BinaryFn::ApproxEqual, BinaryFn::BothTruthy),
                    PureQuery::All => (BinaryFn::Equal, BinaryFn::BothTruthy),
                    _ => (BinaryFn::Equal, BinaryFn::EitherTruthy),
                };
                let mut joined: Option<ValueId> = None;
                for value in rest {
                    let tested =
                        self.emit(Op::Binary(test, subject, *value), ValueType::Number, span);
                    joined = Some(match joined {
                        Some(previous) => {
                            self.emit(Op::Binary(join, previous, tested), ValueType::Number, span)
                        }
                        None => tested,
                    });
                }
                match joined {
                    Some(joined) => joined,
                    None => return self.poisoned_zero(span),
                }
            }
        };
        self.plain(id, ValueType::Number)
    }

    pub(crate) fn math_callee(
        &mut self,
        name: &str,
        argument_count: Option<usize>,
        span: Span,
    ) -> ControlFlow<Lowered, MathName> {
        let Some(function) = MathName::lookup(name) else {
            return ControlFlow::Break(self.error(
                ErrorKind::UnknownFunction,
                span,
                format!("no function `math.{name}`"),
            ));
        };
        if function == MathName::Pi {
            if argument_count.is_some() {
                return ControlFlow::Break(self.error(
                    ErrorKind::Arity,
                    span,
                    "`math.pi` has no argument list",
                ));
            }
            return ControlFlow::Break(self.number(core::f32::consts::PI, span));
        }
        let Some(argument_count) = argument_count else {
            return ControlFlow::Break(self.error(
                ErrorKind::Arity,
                span,
                format!("`math.{name}` needs an argument list"),
            ));
        };
        if argument_count != function.arity() {
            return ControlFlow::Break(self.error(
                ErrorKind::Arity,
                span,
                format!(
                    "`math.{name}` takes {} arguments, not {}",
                    function.arity(),
                    argument_count
                ),
            ));
        }
        if matches!(function, MathName::Random(_)) {
            return ControlFlow::Break(self.error(
                ErrorKind::Unsupported,
                span,
                format!("`math.{name}` belongs to a later milestone"),
            ));
        }
        if function.milestone() > self.milestone {
            return ControlFlow::Break(self.error(
                ErrorKind::Unsupported,
                span,
                format!("`math.{name}` belongs to a later milestone"),
            ));
        }
        ControlFlow::Continue(function)
    }

    pub(crate) fn math_op(
        &mut self,
        function: MathName,
        values: &[ValueId],
        span: Span,
    ) -> Lowered {
        let op = match (function, values) {
            (MathName::Unary(function), [a]) => Op::Unary(function, *a),
            (MathName::Binary(function), [a, b]) => Op::Binary(function, *a, *b),
            (MathName::Ternary(function), [a, b, c]) => Op::Ternary(function, *a, *b, *c),
            _ => return self.poisoned_zero(span),
        };
        let id = self.emit(op, ValueType::Number, span);
        self.plain(id, ValueType::Number)
    }

    pub(crate) fn array_elements(
        &mut self,
        name: &str,
        span: Span,
    ) -> ControlFlow<Lowered, ArrayElements> {
        let Some(resources) = self.resources else {
            return ControlFlow::Break(self.error(
                ErrorKind::Misplaced,
                span,
                "an array outside a render controller",
            ));
        };
        let Some(elements) = resources.array(name) else {
            return ControlFlow::Break(self.error(
                ErrorKind::Misplaced,
                span,
                format!("no array `array.{name}`"),
            ));
        };
        let raw = elements.raw();
        let value_type = elements.element_type();
        if raw.is_empty() {
            return ControlFlow::Break(self.error(
                ErrorKind::StaticType,
                span,
                format!("`array.{name}` is empty"),
            ));
        }
        ControlFlow::Continue(ArrayElements { raw, value_type })
    }

    pub(crate) fn table_lookup(
        &mut self,
        elements: ArrayElements,
        index: ValueId,
        span: Span,
    ) -> Lowered {
        let ArrayElements { raw, value_type } = elements;
        let table = match u16::try_from(self.tables.len()) {
            Ok(table) => table,
            Err(_) => return self.error(ErrorKind::StaticType, span, "too many arrays"),
        };
        self.tables.push(raw);
        let id = self.emit(Op::Table(table, index), value_type, span);
        let rate = self
            .values
            .get(id.index())
            .map_or(Rate::Load, |data| data.rate.max(Rate::Load));
        if let Some(data) = self.values.get_mut(id.index()) {
            data.rate = rate;
        }
        self.plain(id, value_type)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PureQuery {
    InRange,
    ApproxEq,
    All,
    Any,
}

impl PureQuery {
    pub(crate) fn lookup(name: &str) -> Option<Self> {
        match name {
            "in_range" => Some(Self::InRange),
            "approx_eq" => Some(Self::ApproxEq),
            "all" => Some(Self::All),
            "any" => Some(Self::Any),
            _ => None,
        }
    }

    fn accepts(self, count: usize) -> bool {
        match self {
            Self::InRange => count == 3,
            Self::ApproxEq => count >= 2,
            Self::All | Self::Any => count >= 3,
        }
    }
}
