use core::num::NonZeroU32;

use crate::distance::DistanceParams;
use crate::end_island::EndIslandParams;
use crate::gradient::GradientParams;
use crate::noise_node::NoiseFunctionParams;
use crate::spline::CompiledSpline;
use mcrs_minecraft_core::Axis;
use mcrs_minecraft_noise::blended::BlendedNoise;
use mcrs_minecraft_noise::jmath;
use mcrs_minecraft_noise::strata::{ALL_AXES, AXIS_X, AXIS_Y, AXIS_Z, Axes, NO_AXES, axis_bit};
use mcrs_minecraft_numeric::{self as numeric, Divisor};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnaryOp {
    Abs,
    Square,
    Cube,
    Sqrt,
    Reciprocal,
    Negate,
    Squeeze,
    Log,
    Sign,
}

impl UnaryOp {
    #[inline]
    pub fn apply(self, v: f32) -> f32 {
        match self {
            UnaryOp::Abs => v.abs(),
            UnaryOp::Square => v * v,
            UnaryOp::Cube => v * v * v,
            UnaryOp::Sqrt => v.sqrt(),
            UnaryOp::Reciprocal => 1.0 / v,
            UnaryOp::Negate => -v,
            UnaryOp::Squeeze => {
                let c = numeric::clamp_f32(v, -1.0, 1.0);
                c / 2.0 - (c * c * c) / 24.0
            }
            UnaryOp::Log => jmath::ln_f32(v),
            UnaryOp::Sign => jmath::sign_f32(v),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Min,
    Max,
    Pow,
}

impl BinaryOp {
    #[inline]
    pub(crate) fn apply(self, a: f32, b: f32) -> f32 {
        match self {
            BinaryOp::Add => a + b,
            BinaryOp::Sub => a - b,
            BinaryOp::Mul => a * b,
            BinaryOp::Div => a / b,
            BinaryOp::Min => jmath::vmin(a, b),
            BinaryOp::Max => jmath::vmax(a, b),
            BinaryOp::Pow => numeric::pow_f32(a, b),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RoundKind {
    Floor,
    Round,
    Ceil,
    Truncate,
}

impl RoundKind {
    #[inline]
    pub fn apply(self, v: f32) -> f32 {
        match self {
            RoundKind::Floor => v.floor(),
            RoundKind::Round => (v + 0.5).floor(),
            RoundKind::Ceil => v.ceil(),
            RoundKind::Truncate => {
                if v > 0.0 {
                    v.floor()
                } else {
                    v.ceil()
                }
            }
        }
    }
}

pub type NodeId = u32;

#[derive(Clone, Debug)]
pub enum Node {
    Constant(f32),
    Gradient(GradientParams),
    Noise {
        params: NoiseFunctionParams,
    },
    ShiftB {
        params: NoiseFunctionParams,
    },
    DistanceToPoint(DistanceParams),
    EndOuterIslands(Box<EndIslandParams>),
    OldBlendedNoise(Box<BlendedNoise>),

    Affine {
        input: NodeId,
        scale: f32,
        offset: f32,
    },
    PiecewiseAffine {
        input: NodeId,
        neg_scale: f32,
        pos_scale: f32,
        offset: f32,
    },
    Unary {
        op: UnaryOp,
        input: NodeId,
    },
    Clamp {
        input: NodeId,
        min: f32,
        max: f32,
    },
    ConstBinary {
        op: BinaryOp,
        input: NodeId,
        value: f32,
        swapped: bool,
    },
    IntegerMultipleRound {
        input: NodeId,
        multiple: f32,
        kind: RoundKind,
    },

    Binary {
        op: BinaryOp,
        a: NodeId,
        b: NodeId,
    },
    Round {
        value: NodeId,
        multiple: NodeId,
        kind: RoundKind,
    },

    Lerp {
        alpha: NodeId,
        first: NodeId,
        second: NodeId,
    },
    ShiftedNoise {
        params: NoiseFunctionParams,
        x: NodeId,
        y: NodeId,
        z: NodeId,
    },
    RangeChoice {
        input: NodeId,
        min_inclusive: f32,
        max_exclusive: f32,
        when_in: NodeId,
        when_out: NodeId,
    },
    ConstRangeChoice {
        input: NodeId,
        min_inclusive: f32,
        max_exclusive: f32,
        when_in: f32,
        when_out: f32,
    },
    IntervalSelect {
        input: NodeId,
        thresholds: Box<[f32]>,
        arms: Box<[NodeId]>,
    },
    Spline {
        spline: Box<CompiledSpline>,
        coords: Box<[NodeId]>,
    },

    Interpolated {
        input: NodeId,
        cell_xz: Divisor<NonZeroU32>,
        cell_y: Divisor<NonZeroU32>,
        cell: usize,
    },
    Slice {
        input: NodeId,
        axis: Axis,
        coordinate: i32,
    },
    FindTopSurface {
        density: NodeId,
        upper_bound: NodeId,
        lower_bound: i32,
        cell_height: Divisor<NonZeroU32>,
        hoisted: Box<[NodeId]>,
    },
}

impl Node {
    pub(crate) fn samples_per_element(&self) -> bool {
        matches!(
            self,
            Node::Noise { .. }
                | Node::ShiftedNoise { .. }
                | Node::ShiftB { .. }
                | Node::OldBlendedNoise(_)
                | Node::DistanceToPoint(_)
                | Node::EndOuterIslands(_)
                | Node::Spline { .. }
                | Node::FindTopSurface { .. }
        )
    }

    pub fn visit_inputs(&self, f: &mut impl FnMut(NodeId)) {
        match self {
            Node::Constant(_)
            | Node::Gradient(_)
            | Node::Noise { .. }
            | Node::ShiftB { .. }
            | Node::DistanceToPoint(_)
            | Node::EndOuterIslands(_)
            | Node::OldBlendedNoise(_) => {}

            Node::Affine { input, .. }
            | Node::PiecewiseAffine { input, .. }
            | Node::Unary { input, .. }
            | Node::Clamp { input, .. }
            | Node::ConstBinary { input, .. }
            | Node::IntegerMultipleRound { input, .. }
            | Node::ConstRangeChoice { input, .. } => f(*input),

            Node::Binary { a, b, .. } => {
                f(*a);
                f(*b);
            }
            Node::Round {
                value, multiple, ..
            } => {
                f(*value);
                f(*multiple);
            }

            Node::Lerp {
                alpha,
                first,
                second,
            } => {
                f(*alpha);
                f(*first);
                f(*second);
            }
            Node::ShiftedNoise { x, y, z, .. } => {
                f(*x);
                f(*y);
                f(*z);
            }
            Node::RangeChoice {
                input,
                when_in,
                when_out,
                ..
            } => {
                f(*input);
                f(*when_in);
                f(*when_out);
            }
            Node::IntervalSelect { input, arms, .. } => {
                f(*input);
                arms.iter().copied().for_each(&mut *f);
            }
            Node::Spline { coords, .. } => coords.iter().copied().for_each(&mut *f),

            Node::Interpolated { input, .. } | Node::Slice { input, .. } => f(*input),
            Node::FindTopSurface {
                density,
                upper_bound,
                ..
            } => {
                f(*density);
                f(*upper_bound);
            }
        }
    }

    pub fn visit_inputs_mut(&mut self, f: &mut impl FnMut(&mut NodeId)) {
        fn rewrite_all(slice: &mut [NodeId], f: &mut impl FnMut(&mut NodeId)) {
            for id in slice {
                f(id);
            }
        }
        match self {
            Node::Constant(_)
            | Node::Gradient(_)
            | Node::Noise { .. }
            | Node::ShiftB { .. }
            | Node::DistanceToPoint(_)
            | Node::EndOuterIslands(_)
            | Node::OldBlendedNoise(_) => {}

            Node::Affine { input, .. }
            | Node::PiecewiseAffine { input, .. }
            | Node::Unary { input, .. }
            | Node::Clamp { input, .. }
            | Node::ConstBinary { input, .. }
            | Node::IntegerMultipleRound { input, .. }
            | Node::ConstRangeChoice { input, .. }
            | Node::Interpolated { input, .. }
            | Node::Slice { input, .. } => f(input),

            Node::Binary { a, b, .. } => {
                f(a);
                f(b);
            }
            Node::Round {
                value, multiple, ..
            } => {
                f(value);
                f(multiple);
            }
            Node::Lerp {
                alpha,
                first,
                second,
            } => {
                f(alpha);
                f(first);
                f(second);
            }
            Node::ShiftedNoise { x, y, z, .. } => {
                f(x);
                f(y);
                f(z);
            }
            Node::RangeChoice {
                input,
                when_in,
                when_out,
                ..
            } => {
                f(input);
                f(when_in);
                f(when_out);
            }
            Node::IntervalSelect { input, arms, .. } => {
                f(input);
                rewrite_all(arms, f);
            }
            Node::Spline { coords, .. } => rewrite_all(coords, f),
            Node::FindTopSurface {
                density,
                upper_bound,
                hoisted,
                ..
            } => {
                f(density);
                f(upper_bound);
                for id in hoisted {
                    f(id);
                }
            }
        }
    }

    pub(crate) fn visit_local_inputs(&self, f: &mut impl FnMut(NodeId)) {
        match self {
            Node::Interpolated { .. } | Node::Slice { .. } => {}
            Node::FindTopSurface {
                upper_bound,
                hoisted,
                ..
            } => {
                f(*upper_bound);
                hoisted.iter().copied().for_each(&mut *f);
            }
            other => other.visit_inputs(f),
        }
    }
}

pub fn node_axes(node: &Node, axes: &[Axes]) -> Axes {
    let at = |id: NodeId| axes.get(id as usize).copied().unwrap_or(NO_AXES);
    match node {
        Node::Constant(_) => NO_AXES,
        Node::Gradient(g) => axis_bit(g.axis),
        Node::Noise { params } => params.axes(),
        Node::ShiftedNoise { params, x, y, z } => params.axes() | at(*x) | at(*y) | at(*z),
        Node::ShiftB { .. } | Node::EndOuterIslands(_) => AXIS_X | AXIS_Z,
        Node::DistanceToPoint(_) | Node::OldBlendedNoise(_) => ALL_AXES,
        Node::FindTopSurface {
            density,
            upper_bound,
            ..
        } => (at(*density) | at(*upper_bound)) & !AXIS_Y,
        Node::Interpolated { input, .. } => at(*input) | AXIS_X | AXIS_Z,
        Node::Slice { input, axis, .. } => at(*input) & !axis_bit(*axis),
        other => {
            let mut union = NO_AXES;
            other.visit_inputs(&mut |id| union |= at(id));
            union
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visit_inputs_reaches_every_edge_of_a_select() {
        let node = Node::IntervalSelect {
            input: 7,
            thresholds: vec![0.0, 1.0].into(),
            arms: vec![10, 11, 12].into(),
        };
        let mut seen = Vec::new();
        node.visit_inputs(&mut |id| seen.push(id));
        assert_eq!(seen, vec![7, 10, 11, 12]);
    }
}
