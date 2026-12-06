use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::mem;
use core::ops::ControlFlow;

use hashbrown::HashMap;

use crate::diagnostic::{Diagnostic, ErrorKind, Span, Warning, WarningKind};
use crate::ir::{Op, Region, ValueData, ValueId};
use crate::layout::VariableLayout;
use crate::math::{BinaryFn, MathName, TernaryFn};
use crate::query::{Argument, QueryBinding, QueryHost, Resolution, UseContext};
use crate::value::{Milestone, Rate, Resource, ResourceKind, ValueType};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Lowered {
    pub(crate) value: ValueId,
    pub(crate) value_type: ValueType,
    pub(crate) missing: Option<ValueId>,
    pub(crate) binding: Option<QueryBinding>,
    pub(crate) poisoned: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Temp {
    pub(crate) value: ValueId,
    pub(crate) value_type: ValueType,
    pub(crate) missing: ValueId,
}

struct Merge {
    then: ValueId,
    otherwise: ValueId,
    value_type: ValueType,
}

enum TempMerge {
    Same(Temp),
    Merged(ValueType),
}

struct BranchEnd {
    result: Lowered,
    temps: HashMap<Box<str>, Temp>,
    terminated: bool,
    region: Region,
}

pub(crate) struct Lowering<'a, H> {
    pub(crate) host: &'a mut H,
    pub(crate) layout: &'a mut VariableLayout,
    pub(crate) milestone: Milestone,
    pub(crate) resources: Option<&'a ResourceSet>,
    pub(crate) values: Vec<ValueData>,
    pub(crate) regions: Vec<Region>,
    pub(crate) tables: Vec<Vec<u64>>,
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) warnings: Vec<Warning>,
    pub(crate) temps: HashMap<Box<str>, Temp>,
    pub(crate) coalesce_depth: u32,
    pub(crate) miss_checks: u32,
    pub(crate) output: Option<ValueType>,
    pub(crate) terminated: bool,
}

impl<H: QueryHost> Lowering<'_, H> {
    pub(crate) fn error(
        &mut self,
        kind: ErrorKind,
        span: Span,
        message: impl Into<String>,
    ) -> Lowered {
        self.diagnostics.push(Diagnostic::new(kind, span, message));
        let mut zero = self.number(0.0, span);
        zero.poisoned = true;
        zero
    }

    fn rate_of(&self, op: &Op) -> Rate {
        op.operands()
            .as_slice()
            .iter()
            .filter_map(|id| self.values.get(id.index()))
            .map(|data| data.rate)
            .max()
            .unwrap_or(Rate::Constant)
    }

    pub(crate) fn push(
        &mut self,
        op: Op,
        value_type: ValueType,
        rate: Rate,
        span: Span,
    ) -> ValueId {
        let id = ValueId(u32::try_from(self.values.len()).unwrap_or(u32::MAX));
        self.values.push(ValueData {
            op,
            value_type,
            rate,
            span,
        });
        if let Some(region) = self.regions.last_mut() {
            region.insts.push(id);
        }
        id
    }

    pub(crate) fn emit(&mut self, op: Op, value_type: ValueType, span: Span) -> ValueId {
        let rate = self.rate_of(&op);
        self.push(op, value_type, rate, span)
    }

    pub(crate) fn plain(&self, value: ValueId, value_type: ValueType) -> Lowered {
        Lowered {
            value,
            value_type,
            missing: None,
            binding: None,
            poisoned: false,
        }
    }

    pub(crate) fn number(&mut self, value: f32, span: Span) -> Lowered {
        let id = self.push(Op::Const(value), ValueType::Number, Rate::Constant, span);
        self.plain(id, ValueType::Number)
    }

    pub(crate) fn constant_id(&mut self, value: f32) -> ValueId {
        self.push(
            Op::Const(value),
            ValueType::Number,
            Rate::Constant,
            Span::default(),
        )
    }

    pub(crate) fn zero_of(&mut self, value_type: ValueType) -> ValueId {
        if value_type.is_bits() {
            self.push(
                Op::ConstBits(0),
                value_type,
                Rate::Constant,
                Span::default(),
            )
        } else {
            self.constant_id(0.0)
        }
    }

    pub(crate) fn ret(&mut self, result: Lowered, span: Span) {
        self.unify_output(result, span);
        self.emit(Op::Return(result.value), result.value_type, span);
        self.terminated = true;
    }

    fn unify_output(&mut self, result: Lowered, span: Span) {
        if result.poisoned {
            return;
        }
        match self.output {
            None => self.output = Some(result.value_type),
            Some(output) if output == result.value_type => {}
            Some(_) => {
                self.error(
                    ErrorKind::StaticType,
                    span,
                    "the results of the expression have different types",
                );
            }
        }
    }

    pub(crate) fn discarded(&mut self, lower: impl FnOnce(&mut Self)) {
        let temps = self.temps.clone();
        let terminated = self.terminated;
        let output = self.output;
        self.regions.push(Region::default());
        self.terminated = false;
        lower(self);
        self.regions.pop();
        self.temps = temps;
        self.terminated = terminated;
        self.output = output.or(self.output);
    }

    pub(crate) fn poisoned_zero(&mut self, span: Span) -> Lowered {
        let mut zero = self.number(0.0, span);
        zero.poisoned = true;
        zero
    }

    pub(crate) fn expect_number(&mut self, operand: Lowered, span: Span) -> Option<ValueId> {
        if operand.poisoned {
            return None;
        }
        if operand.value_type == ValueType::Number {
            return Some(operand.value);
        }
        self.error(
            ErrorKind::StaticType,
            span,
            "the operator takes numbers only",
        );
        None
    }

    pub(crate) fn check_missing(&mut self, missing: ValueId, span: Span) {
        let never = matches!(
            self.values.get(missing.index()).map(|data| &data.op),
            Some(Op::Const(value)) if value.to_bits() == 0
        );
        if self.coalesce_depth > 0 && !never {
            self.miss_checks += 1;
            self.emit(Op::MissOr(missing), ValueType::Number, span);
        }
    }

    pub(crate) fn missing_value(&mut self, span: Span) -> Lowered {
        let value = self.constant_id(0.0);
        let missing = self.constant_id(1.0);
        self.check_missing(missing, span);
        Lowered {
            value,
            value_type: ValueType::Number,
            missing: Some(missing),
            binding: None,
            poisoned: false,
        }
    }

    pub(crate) fn bound_query(&mut self, binding: QueryBinding, span: Span) -> Lowered {
        let value = self.push(
            Op::Query(binding.slot),
            binding.value_type,
            binding.rate,
            span,
        );
        let missing = self.push(
            Op::QueryMissing(binding.slot),
            ValueType::Number,
            binding.rate,
            span,
        );
        self.check_missing(missing, span);
        Lowered {
            value,
            value_type: binding.value_type,
            missing: Some(missing),
            binding: Some(binding),
            poisoned: false,
        }
    }

    pub(crate) fn branches(
        &mut self,
        condition: ValueId,
        span: Span,
        then: impl FnOnce(&mut Self) -> Lowered,
        otherwise: impl FnOnce(&mut Self) -> Lowered,
    ) -> Lowered {
        let before = self.temps.clone();
        let then_end = self.branch(then);
        self.temps = before.clone();
        let else_end = self.branch(otherwise);
        let (a, b) = (then_end.result, else_end.result);
        let poisoned = a.poisoned || b.poisoned;
        if a.value_type != b.value_type && !poisoned {
            self.error(
                ErrorKind::StaticType,
                span,
                "the branches give values of different types",
            );
        }
        let mut merges = alloc::vec![Merge {
            then: a.value,
            otherwise: b.value,
            value_type: a.value_type,
        }];
        let has_missing = a.missing.is_some() || b.missing.is_some();
        if has_missing {
            let then = self.flag_or_zero(a.missing);
            let otherwise = self.flag_or_zero(b.missing);
            merges.push(Merge {
                then,
                otherwise,
                value_type: ValueType::Number,
            });
        }
        let temps = self.merge_temps(&then_end.temps, &else_end.temps, span, &mut merges);
        let phis = self.emit_if(condition, then_end.region, else_end.region, &merges, span);

        let mut phi = phis.into_iter();
        let value = phi.next().unwrap_or(condition);
        let missing = if has_missing { phi.next() } else { None };
        self.temps = before;
        for (name, merged) in temps {
            let temp = match merged {
                TempMerge::Same(temp) => temp,
                TempMerge::Merged(value_type) => match (phi.next(), phi.next()) {
                    (Some(value), Some(missing)) => Temp {
                        value,
                        value_type,
                        missing,
                    },
                    _ => continue,
                },
            };
            self.temps.insert(name, temp);
        }
        self.terminated = then_end.terminated && else_end.terminated;
        Lowered {
            value,
            value_type: a.value_type,
            missing,
            binding: None,
            poisoned,
        }
    }

    fn flag_or_zero(&mut self, flag: Option<ValueId>) -> ValueId {
        match flag {
            Some(flag) => flag,
            None => self.constant_id(0.0),
        }
    }

    fn merge_temps(
        &mut self,
        then: &HashMap<Box<str>, Temp>,
        otherwise: &HashMap<Box<str>, Temp>,
        span: Span,
        merges: &mut Vec<Merge>,
    ) -> Vec<(Box<str>, TempMerge)> {
        let mut names: Vec<&Box<str>> = then.keys().chain(otherwise.keys()).collect();
        names.sort();
        names.dedup();
        let mut temps = Vec::with_capacity(names.len());
        for name in names {
            let (then_temp, else_temp) = (then.get(name).copied(), otherwise.get(name).copied());
            if then_temp == else_temp {
                if let Some(temp) = then_temp {
                    temps.push((name.clone(), TempMerge::Same(temp)));
                }
                continue;
            }
            let value_type = then_temp
                .or(else_temp)
                .map_or(ValueType::Number, |temp| temp.value_type);
            let then_temp = self.temp_or_missing(then_temp, value_type);
            let else_temp = self.temp_or_missing(else_temp, value_type);
            if then_temp.value_type != else_temp.value_type {
                self.error(
                    ErrorKind::StaticType,
                    span,
                    format!("`temp.{name}` holds values of different types in the branches"),
                );
                continue;
            }
            merges.push(Merge {
                then: then_temp.value,
                otherwise: else_temp.value,
                value_type,
            });
            merges.push(Merge {
                then: then_temp.missing,
                otherwise: else_temp.missing,
                value_type: ValueType::Number,
            });
            temps.push((name.clone(), TempMerge::Merged(value_type)));
        }
        temps
    }

    fn emit_if(
        &mut self,
        condition: ValueId,
        mut then: Region,
        mut otherwise: Region,
        merges: &[Merge],
        span: Span,
    ) -> Vec<ValueId> {
        then.yields.extend(merges.iter().map(|merge| merge.then));
        otherwise
            .yields
            .extend(merges.iter().map(|merge| merge.otherwise));
        let rate = then
            .yields
            .iter()
            .chain(&otherwise.yields)
            .chain([&condition])
            .filter_map(|id| self.values.get(id.index()))
            .map(|data| data.rate)
            .max()
            .unwrap_or(Rate::Constant);
        let mut results = Vec::with_capacity(merges.len());
        for merge in merges {
            results.push(self.values_len());
            self.values.push(ValueData {
                op: Op::Phi,
                value_type: merge.value_type,
                rate,
                span,
            });
        }
        let value_type = merges
            .first()
            .map_or(ValueType::Number, |merge| merge.value_type);
        self.emit(
            Op::If {
                condition,
                then,
                otherwise,
                results: results.clone(),
            },
            value_type,
            span,
        );
        results
    }

    fn values_len(&self) -> ValueId {
        ValueId(u32::try_from(self.values.len()).unwrap_or(u32::MAX))
    }

    fn temp_or_missing(&mut self, temp: Option<Temp>, value_type: ValueType) -> Temp {
        if let Some(temp) = temp {
            return temp;
        }
        let value = self.zero_of(value_type);
        let missing = self.constant_id(1.0);
        Temp {
            value,
            value_type,
            missing,
        }
    }

    fn branch(&mut self, lower: impl FnOnce(&mut Self) -> Lowered) -> BranchEnd {
        self.regions.push(Region::default());
        let terminated = mem::replace(&mut self.terminated, false);
        let result = lower(self);
        let branch_terminated = mem::replace(&mut self.terminated, terminated);
        let region = self.regions.pop().unwrap_or_default();
        BranchEnd {
            result,
            temps: self.temps.clone(),
            terminated: branch_terminated,
            region,
        }
    }
}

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

#[derive(Clone, Debug, PartialEq)]
pub enum ResourceArray {
    Numbers(Vec<f32>),
    Resources(Vec<Resource>),
}

impl ResourceArray {
    pub(crate) fn element_type(&self) -> ValueType {
        match self {
            Self::Numbers(_) => ValueType::Number,
            Self::Resources(_) => ValueType::Resource,
        }
    }

    pub(crate) fn raw(&self) -> Vec<u64> {
        match self {
            Self::Numbers(numbers) => numbers.iter().map(|n| u64::from(n.to_bits())).collect(),
            Self::Resources(resources) => resources.iter().map(|r| r.to_bits()).collect(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResourceSet {
    names: HashMap<(ResourceKind, Box<str>), u32>,
    arrays: HashMap<Box<str>, ResourceArray>,
}

impl ResourceSet {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, kind: ResourceKind, name: &str, id: u32) {
        self.names
            .insert((kind, name.to_ascii_lowercase().into_boxed_str()), id);
    }

    pub fn insert_array(&mut self, name: &str, array: ResourceArray) {
        self.arrays
            .insert(name.to_ascii_lowercase().into_boxed_str(), array);
    }

    #[must_use]
    pub fn resource(&self, kind: ResourceKind, name: &str) -> Option<Resource> {
        self.names
            .get(&(kind, Box::from(name)))
            .map(|id| Resource { kind, id: *id })
    }

    #[must_use]
    pub fn array(&self, name: &str) -> Option<&ResourceArray> {
        self.arrays.get(name)
    }
}
