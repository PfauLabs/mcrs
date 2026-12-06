use alloc::boxed::Box;
use alloc::format;
use alloc::vec::Vec;
use core::ops::ControlFlow;

use hashbrown::HashMap;

use crate::diagnostic::{Diagnostic, ErrorKind, Span, Warning};
use crate::ir::{Function, Op, Region, ValueId};
use crate::layout::VariableLayout;
use crate::lower_call::PureQuery;
use crate::lowering::{Lowered, Lowering, Temp};
use crate::math::{BinaryFn, UnaryFn};
use crate::query::{Argument, Literal, QueryHost};
use crate::resource::ResourceSet;
use crate::syntax::{
    BinaryOp, Body, Expr, ExprKind, Stmt, StmtKind, Syntax, UnaryOp, VariableSpace,
};
use crate::value::{Milestone, Rate, ValueType};

pub(crate) struct LowerOutput {
    pub function: Function,
    pub warnings: Vec<Warning>,
}

pub(crate) fn lower<H: QueryHost>(
    syntax: &Syntax,
    layout: &mut VariableLayout,
    host: &mut H,
    milestone: Milestone,
    resources: Option<&ResourceSet>,
) -> Result<LowerOutput, Vec<Diagnostic>> {
    let mut lowering = Lowering {
        host,
        layout,
        milestone,
        resources,
        values: Vec::new(),
        regions: alloc::vec![Region::default()],
        tables: Vec::new(),
        diagnostics: Vec::new(),
        warnings: Vec::new(),
        temps: HashMap::new(),
        coalesce_depth: 0,
        miss_checks: 0,
        output: None,
        terminated: false,
    };
    match &syntax.body {
        Body::Simple(expr) => {
            let result = lowering.expr(expr);
            lowering.ret(result, expr.span);
        }
        Body::Complex(statements) => {
            lowering.statements(statements);
            if !lowering.terminated {
                let zero = lowering.number(0.0, Span::default());
                lowering.ret(zero, Span::default());
            }
        }
    }
    if !lowering.diagnostics.is_empty() {
        return Err(lowering.diagnostics);
    }
    let body = lowering.regions.pop().unwrap_or_default();
    Ok(LowerOutput {
        function: Function {
            values: lowering.values,
            body,
            tables: lowering.tables,
            output: lowering.output.unwrap_or(ValueType::Number),
        },
        warnings: lowering.warnings,
    })
}

impl<H: QueryHost> Lowering<'_, H> {
    fn statements(&mut self, statements: &[Stmt]) {
        for statement in statements {
            if self.terminated {
                self.discarded(|this| this.statement(statement));
            } else {
                self.statement(statement);
            }
        }
    }

    fn statement(&mut self, statement: &Stmt) {
        match &statement.kind {
            StmtKind::Empty => {}
            StmtKind::Expr(expr) => {
                self.expr(expr);
            }
            StmtKind::Assign(target, value) => self.assign(target, value, statement.span),
            StmtKind::Return(expr) => {
                let result = self.expr(expr);
                self.ret(result, statement.span);
            }
            StmtKind::Block(statements) => self.statements(statements),
            StmtKind::Break | StmtKind::Continue => {
                self.error(
                    ErrorKind::Misplaced,
                    statement.span,
                    "`break` and `continue` need a loop",
                );
            }
            StmtKind::Loop(..) => {
                self.error(
                    ErrorKind::Unsupported,
                    statement.span,
                    "`loop` is not supported",
                );
            }
            StmtKind::ForEach(..) => {
                self.error(
                    ErrorKind::Unsupported,
                    statement.span,
                    "`for_each` is not supported",
                );
            }
        }
    }

    fn assign(&mut self, target: &Expr, value: &Expr, span: Span) {
        match &target.kind {
            ExprKind::Variable {
                space: VariableSpace::Variable,
                path,
            } => {
                if path.len() > 1 {
                    self.error(
                        ErrorKind::Unsupported,
                        target.span,
                        "struct variables are not supported",
                    );
                    return;
                }
                let name = path.first().map_or("", |name| &**name);
                let result = self.expr(value);
                if result.poisoned {
                    return;
                }
                if result.value_type == ValueType::Resource {
                    self.error(
                        ErrorKind::StaticType,
                        value.span,
                        "a resource cannot be stored in a variable",
                    );
                    return;
                }
                let slot = if let Ok(slot) = self.layout.declare(name, result.value_type) {
                    slot
                } else {
                    self.error(
                        ErrorKind::StaticType,
                        span,
                        format!("`variable.{name}` holds a value of another type"),
                    );
                    return;
                };
                let missing = match result.missing {
                    Some(missing) => missing,
                    None => self.constant_id(0.0),
                };
                self.emit(
                    Op::StoreVar {
                        slot,
                        value: result.value,
                        missing,
                    },
                    result.value_type,
                    span,
                );
            }
            ExprKind::Variable {
                space: VariableSpace::Temp,
                path,
            } => {
                if path.len() > 1 {
                    self.error(
                        ErrorKind::TempStruct,
                        target.span,
                        "a temporary variable has one name",
                    );
                    return;
                }
                let name = path.first().map_or("", |name| &**name);
                let result = self.expr(value);
                if result.value_type == ValueType::Resource && !result.poisoned {
                    self.error(
                        ErrorKind::StaticType,
                        value.span,
                        "a resource cannot be stored in a variable",
                    );
                    return;
                }
                let missing = match result.missing {
                    Some(missing) => missing,
                    None => self.constant_id(0.0),
                };
                self.temps.insert(
                    name.into(),
                    Temp {
                        value: result.value,
                        value_type: result.value_type,
                        missing,
                    },
                );
            }
            _ => {
                self.error(
                    ErrorKind::Unsupported,
                    target.span,
                    "an assignment through `->` is not supported",
                );
            }
        }
    }

    fn expr(&mut self, expr: &Expr) -> Lowered {
        let span = expr.span;
        match &expr.kind {
            ExprKind::Number(value) => self.number(*value, span),
            ExprKind::Bool(value) => self.number(if *value { 1.0 } else { 0.0 }, span),
            ExprKind::String(text) => {
                let id = self.push(
                    Op::ConstBits(crate::value::string_hash(text)),
                    ValueType::String,
                    Rate::Constant,
                    span,
                );
                self.plain(id, ValueType::String)
            }
            ExprKind::This => {
                let id = self.push(Op::This, ValueType::Number, Rate::AnimationFrame, span);
                self.plain(id, ValueType::Number)
            }
            ExprKind::Unary(op, operand) => {
                let operand = self.expr(operand);
                let Some(operand) = self.expect_number(operand, span) else {
                    return self.poisoned_zero(span);
                };
                let function = match op {
                    UnaryOp::Not => UnaryFn::Not,
                    UnaryOp::Negate => UnaryFn::Negate,
                };
                let id = self.emit(Op::Unary(function, operand), ValueType::Number, span);
                self.plain(id, ValueType::Number)
            }
            ExprKind::Binary(BinaryOp::And, left, right) => self.and(left, right, span),
            ExprKind::Binary(BinaryOp::Or, left, right) => self.or(left, right, span),
            ExprKind::Binary(op, left, right) => self.binary(*op, left, right, span),
            ExprKind::Conditional {
                condition,
                then,
                otherwise,
            } => self.conditional(condition, then, otherwise.as_deref(), span),
            ExprKind::Coalesce(left, right) => self.coalesce(left, right, span),
            ExprKind::Block(statements) => {
                self.statements(statements);
                self.number(0.0, span)
            }
            ExprKind::AssignGroup(target, value) => {
                self.assign(target, value, span);
                self.number(0.0, span)
            }
            ExprKind::Query {
                name,
                arguments,
                path,
            } => self.query(name, arguments.as_deref(), path, span),
            ExprKind::Math { name, arguments } => self.math(name, arguments.as_deref(), span),
            ExprKind::Variable { space, path } => self.variable(*space, path, span),
            ExprKind::Resource { kind, name } => {
                let Some(resources) = self.resources else {
                    return self.error(
                        ErrorKind::Misplaced,
                        span,
                        "a resource outside a render controller",
                    );
                };
                let Some(resource) = resources.resource(*kind, name) else {
                    return self.error(
                        ErrorKind::UnknownResource,
                        span,
                        format!("no resource with the short name `{name}`"),
                    );
                };
                let id = self.push(
                    Op::ConstBits(resource.to_bits()),
                    ValueType::Resource,
                    Rate::Load,
                    span,
                );
                self.plain(id, ValueType::Resource)
            }
            ExprKind::Array(_) => {
                self.error(ErrorKind::StaticType, span, "an array needs an index")
            }
            ExprKind::Index(array, index) => self.index(array, index, span),
            ExprKind::Arrow(..) => {
                self.error(ErrorKind::Unsupported, span, "`->` is not supported")
            }
        }
    }

    fn binary(&mut self, op: BinaryOp, left_expr: &Expr, right_expr: &Expr, span: Span) -> Lowered {
        let left = self.expr(left_expr);
        let right = self.expr(right_expr);
        if left.poisoned || right.poisoned {
            return self.poisoned_zero(span);
        }
        let function = match op {
            BinaryOp::Add => BinaryFn::Add,
            BinaryOp::Subtract => BinaryFn::Subtract,
            BinaryOp::Multiply => BinaryFn::Multiply,
            BinaryOp::Divide => BinaryFn::Divide,
            BinaryOp::Less => BinaryFn::Less,
            BinaryOp::LessEqual => BinaryFn::LessEqual,
            BinaryOp::Greater => BinaryFn::Greater,
            BinaryOp::GreaterEqual => BinaryFn::GreaterEqual,
            BinaryOp::Equal | BinaryOp::NotEqual => {
                return self.equality(
                    op == BinaryOp::NotEqual,
                    left,
                    right,
                    left_expr,
                    right_expr,
                    span,
                );
            }
            BinaryOp::And | BinaryOp::Or => BinaryFn::BothTruthy,
        };
        if left.value_type != ValueType::Number || right.value_type != ValueType::Number {
            return self.error(
                ErrorKind::StaticType,
                span,
                "the operator takes numbers only",
            );
        }
        let id = self.emit(
            Op::Binary(function, left.value, right.value),
            ValueType::Number,
            span,
        );
        self.plain(id, ValueType::Number)
    }

    fn equality(
        &mut self,
        negate: bool,
        left: Lowered,
        right: Lowered,
        left_expr: &Expr,
        right_expr: &Expr,
        span: Span,
    ) -> Lowered {
        for (operand, other) in [(left, right_expr), (right, left_expr)] {
            if let (Some(binding), Some(literal)) = (operand.binding, literal_of(other))
                && let Err(error) = self.host.check_comparison(binding, literal)
            {
                return self.error(error.kind, span, error.message);
            }
        }
        let id = match (left.value_type, right.value_type) {
            (ValueType::Number, ValueType::Number) => {
                let function = if negate {
                    BinaryFn::NotEqual
                } else {
                    BinaryFn::Equal
                };
                self.emit(
                    Op::Binary(function, left.value, right.value),
                    ValueType::Number,
                    span,
                )
            }
            (ValueType::String, ValueType::String) => self.emit(
                Op::CompareBits {
                    negate,
                    a: left.value,
                    b: right.value,
                },
                ValueType::Number,
                span,
            ),
            (ValueType::String, ValueType::Number) | (ValueType::Number, ValueType::String) => {
                self.constant_id(if negate { 1.0 } else { 0.0 })
            }
            _ => {
                return self.error(ErrorKind::StaticType, span, "a resource cannot be compared");
            }
        };
        self.plain(id, ValueType::Number)
    }

    fn variable(&mut self, space: VariableSpace, path: &[Box<str>], span: Span) -> Lowered {
        match space {
            VariableSpace::Variable => {
                if path.len() > 1 {
                    return self.error(
                        ErrorKind::Unsupported,
                        span,
                        "struct variables are not supported",
                    );
                }
                let name = path.first().map_or("", |name| &**name);
                let (slot, value_type) = match self.layout.slot(name) {
                    Some(slot) => (
                        slot,
                        self.layout.value_type(name).unwrap_or(ValueType::Number),
                    ),
                    None => match self.layout.declare(name, ValueType::Number) {
                        Ok(slot) => (slot, ValueType::Number),
                        Err(_) => {
                            return self.error(ErrorKind::StaticType, span, "too many variables");
                        }
                    },
                };
                let value = self.push(Op::LoadVar(slot), value_type, Rate::EntityFrame, span);
                let missing = self.push(
                    Op::VarMissing(slot),
                    ValueType::Number,
                    Rate::EntityFrame,
                    span,
                );
                self.check_missing(missing, span);
                Lowered {
                    value,
                    value_type,
                    missing: Some(missing),
                    binding: None,
                    poisoned: false,
                }
            }
            VariableSpace::Temp => {
                if path.len() > 1 {
                    return self.error(
                        ErrorKind::TempStruct,
                        span,
                        "a temporary variable has one name",
                    );
                }
                let name = path.first().map_or("", |name| &**name);
                let Some(temp) = self.temps.get(name).copied() else {
                    return self.missing_value(span);
                };
                self.check_missing(temp.missing, span);
                Lowered {
                    value: temp.value,
                    value_type: temp.value_type,
                    missing: Some(temp.missing),
                    binding: None,
                    poisoned: false,
                }
            }
            VariableSpace::Context => {
                let name = path.join(".");
                match self.host.resolve_context(&name) {
                    Some(binding) => self.bound_query(binding, span),
                    None => self.missing_value(span),
                }
            }
        }
    }

    fn and(&mut self, left: &Expr, right: &Expr, span: Span) -> Lowered {
        let condition = self.expr(left);
        let Some(condition) = self.expect_number(condition, left.span) else {
            return self.poisoned_zero(span);
        };
        self.branches(
            condition,
            span,
            |this| {
                let operand = this.expr(right);
                let Some(operand) = this.expect_number(operand, right.span) else {
                    return this.poisoned_zero(span);
                };
                let id = this.emit(Op::Unary(UnaryFn::Truthy, operand), ValueType::Number, span);
                this.plain(id, ValueType::Number)
            },
            |this| this.number(0.0, span),
        )
    }

    fn or(&mut self, left: &Expr, right: &Expr, span: Span) -> Lowered {
        let condition = self.expr(left);
        let Some(condition) = self.expect_number(condition, left.span) else {
            return self.poisoned_zero(span);
        };
        self.branches(
            condition,
            span,
            |this| this.number(1.0, span),
            |this| {
                let operand = this.expr(right);
                let Some(operand) = this.expect_number(operand, right.span) else {
                    return this.poisoned_zero(span);
                };
                let id = this.emit(Op::Unary(UnaryFn::Truthy, operand), ValueType::Number, span);
                this.plain(id, ValueType::Number)
            },
        )
    }

    fn conditional(
        &mut self,
        condition: &Expr,
        then: &Expr,
        otherwise: Option<&Expr>,
        span: Span,
    ) -> Lowered {
        let test = self.expr(condition);
        let Some(test) = self.expect_number(test, condition.span) else {
            return self.poisoned_zero(span);
        };
        self.branches(
            test,
            span,
            |this| this.expr(then),
            |this| match otherwise {
                Some(otherwise) => this.expr(otherwise),
                None => this.number(0.0, span),
            },
        )
    }

    fn coalesce(&mut self, left: &Expr, right: &Expr, span: Span) -> Lowered {
        let outer = self.coalesce_depth > 0;
        let saved = outer.then(|| self.emit(Op::MissTake, ValueType::Number, span));
        let checks = self.miss_checks;
        self.coalesce_depth += 1;
        let value = self.expr(left);
        self.coalesce_depth -= 1;
        if value.value_type == ValueType::Resource && !value.poisoned {
            return self.error(
                ErrorKind::StaticType,
                span,
                "`??` does not apply to a resource",
            );
        }
        if self.miss_checks == checks {
            if let Some(saved) = saved
                && let Some(region) = self.regions.last_mut()
            {
                region.insts.retain(|id| *id != saved);
            }
            self.discarded(|this| {
                this.expr(right);
            });
            return value;
        }
        let missing = self.emit(Op::MissTake, ValueType::Number, span);
        if let Some(saved) = saved {
            self.emit(Op::MissOr(saved), ValueType::Number, span);
        }
        let mut chosen_left = value;
        chosen_left.missing = None;
        chosen_left.binding = None;
        self.branches(missing, span, |this| this.expr(right), |_| chosen_left)
    }

    fn numbers(&mut self, arguments: &[Expr]) -> Option<Vec<ValueId>> {
        let mut values = Vec::with_capacity(arguments.len());
        for argument in arguments {
            let lowered = self.expr(argument);
            values.push(self.expect_number(lowered, argument.span)?);
        }
        Some(values)
    }

    fn query(
        &mut self,
        name: &str,
        arguments: Option<&[Expr]>,
        path: &[Box<str>],
        span: Span,
    ) -> Lowered {
        if let Some(pure) = PureQuery::lookup(name) {
            let arguments = arguments.unwrap_or_default();
            if let ControlFlow::Break(refused) =
                self.pure_query_check(pure, name, arguments.len(), path, span)
            {
                return refused;
            }
            let Some(values) = self.numbers(arguments) else {
                return self.poisoned_zero(span);
            };
            return self.pure_query_op(pure, &values, span);
        }
        let mut lowered_arguments = Vec::new();
        for argument in arguments.unwrap_or_default() {
            lowered_arguments.push(if let Some(literal) = literal_of(argument) {
                Argument::Literal(literal)
            } else {
                self.expr(argument);
                Argument::Dynamic
            });
        }
        let given = arguments.map(|_| lowered_arguments.as_slice());
        self.resolved_query(name, given, path, span)
    }

    fn math(&mut self, name: &str, arguments: Option<&[Expr]>, span: Span) -> Lowered {
        let function = match self.math_callee(name, arguments.map(<[Expr]>::len), span) {
            ControlFlow::Continue(function) => function,
            ControlFlow::Break(done) => return done,
        };
        let Some(values) = self.numbers(arguments.unwrap_or_default()) else {
            return self.poisoned_zero(span);
        };
        self.math_op(function, &values, span)
    }

    fn index(&mut self, array: &Expr, index: &Expr, span: Span) -> Lowered {
        let ExprKind::Array(name) = &array.kind else {
            return self.error(ErrorKind::StaticType, span, "only an array takes an index");
        };
        let elements = match self.array_elements(name, span) {
            ControlFlow::Continue(elements) => elements,
            ControlFlow::Break(refused) => return refused,
        };
        let index = self.expr(index);
        let Some(index) = self.expect_number(index, span) else {
            return self.poisoned_zero(span);
        };
        self.table_lookup(elements, index, span)
    }
}

fn literal_of(expr: &Expr) -> Option<Literal<'_>> {
    match &expr.kind {
        ExprKind::Number(value) => Some(Literal::Number(*value)),
        ExprKind::Bool(value) => Some(Literal::Bool(*value)),
        ExprKind::String(text) => Some(Literal::String(text)),
        _ => None,
    }
}
