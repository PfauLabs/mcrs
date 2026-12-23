use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::types::{F32, F32X4, I8X16, I32, I32X4, I64};
use cranelift_codegen::ir::{
    Block, BlockArg, BlockCall, ConstantData, Endianness, InstBuilder, JumpTable, JumpTableData,
    MachMemFlags, MemFlagsData, Type, Value,
};
use cranelift_codegen::isa::TargetFrontendConfig;
use cranelift_frontend::{FuncInstBuilder, FunctionBuilder};
use mcrs_minecraft_worldgen_density::density_node::{BinaryOp, Node, UnaryOp};
use mcrs_minecraft_worldgen_density::spline::{Multipoint, SplineValue};

use crate::noise_plane::{Carry, Plane, PlaneKey};
use crate::skip_guard::{CheapSide, SkipGuard, SkipRule};

pub const LANES: usize = 4;

const WRAP_HALF: f64 = 1.6777216E7;
const WRAP_PERIOD: f64 = 3.3554432E7;

#[rustfmt::skip]
pub const GRADIENTS: [f32; 64] = [
    1.0, 1.0, 0.0, 0.0, -1.0, 1.0, 0.0, 0.0, 1.0, -1.0, 0.0, 0.0, -1.0, -1.0, 0.0, 0.0,
    1.0, 0.0, 1.0, 0.0, -1.0, 0.0, 1.0, 0.0, 1.0, 0.0, -1.0, 0.0, -1.0, 0.0, -1.0, 0.0,
    0.0, 1.0, 1.0, 0.0, 0.0, -1.0, 1.0, 0.0, 0.0, 1.0, -1.0, 0.0, 0.0, -1.0, -1.0, 0.0,
    1.0, 1.0, 0.0, 0.0, 0.0, -1.0, 1.0, 0.0, -1.0, 1.0, 0.0, 0.0, 0.0, -1.0, -1.0, 0.0,
];

#[derive(Clone, Copy)]
pub(crate) struct UniformAxis {
    pub(crate) section: Value,
    pub(crate) local: Value,
    pub(crate) fade: Value,
}

#[derive(Clone, Copy)]
pub(crate) struct PlaneAxes {
    x: Value,
    x_minus_one: Value,
    z: Value,
    z_minus_one: Value,
    fade_x: Value,
    fade_z: Value,
    lanes: [Value; 6],
}

pub struct LaneEmitter<'f> {
    function_builder: FunctionBuilder<'f>,
    flags: MemFlagsData,
    lane_flags: MemFlagsData,
    read_flags: MemFlagsData,
}

impl<'f> LaneEmitter<'f> {
    pub fn new(builder: FunctionBuilder<'f>) -> Self {
        let trusted: MemFlagsData = MachMemFlags::trusted().into();
        let read_flags = if cfg!(target_arch = "x86_64") {
            trusted
        } else {
            MachMemFlags::trusted()
                .with_readonly(true)
                .with_can_move(true)
                .into()
        };
        Self {
            function_builder: builder,
            flags: trusted,
            lane_flags: MachMemFlags::new()
                .with_endianness(Endianness::Little)
                .into(),
            read_flags,
        }
    }

    pub fn ins(&mut self) -> FuncInstBuilder<'_, 'f> {
        self.function_builder.ins()
    }

    pub fn finish(mut self, target: TargetFrontendConfig) {
        self.ins().return_(&[]);
        self.function_builder.finalize(target);
    }

    pub(crate) fn create_block(&mut self, params: &[Type]) -> Block {
        let block = self.function_builder.create_block();
        for &param in params {
            self.function_builder.append_block_param(block, param);
        }
        block
    }

    pub(crate) fn append_param(&mut self, block: Block, param: Type) {
        self.function_builder.append_block_param(block, param);
    }

    pub(crate) fn switch_to(&mut self, block: Block) {
        self.function_builder.switch_to_block(block);
    }

    pub(crate) fn seal(&mut self, block: Block) {
        self.function_builder.seal_block(block);
    }

    pub(crate) fn params(&self, block: Block) -> Vec<Value> {
        self.function_builder.block_params(block).to_vec()
    }

    pub(crate) fn jump_table(&mut self, default: Block, targets: &[Block]) -> JumpTable {
        let dfg = &mut self.function_builder.func.dfg;
        let targets: Vec<BlockCall> = targets
            .iter()
            .map(|&target| dfg.block_call(target, &[]))
            .collect();
        let default = dfg.block_call(default, &[]);
        self.function_builder
            .create_jump_table(JumpTableData::new(default, &targets))
    }

    pub(crate) fn flags(&self) -> MemFlagsData {
        self.flags
    }

    pub(crate) fn read_flags(&self) -> MemFlagsData {
        self.read_flags
    }

    pub fn param(&self, block: Block, index: usize) -> Option<Value> {
        self.function_builder
            .block_params(block)
            .get(index)
            .copied()
    }

    pub fn enter(&mut self, block: Block) {
        self.function_builder.switch_to_block(block);
        self.function_builder.seal_block(block);
    }

    pub fn splat(&mut self, value: f32) -> Value {
        let scalar = self.ins().f32const(value);
        self.ins().splat(F32X4, scalar)
    }

    pub(crate) fn mask(&mut self, mask: Value) -> Value {
        let flags = self.lane_flags;
        self.ins().bitcast(F32X4, flags, mask)
    }

    pub(crate) fn select(
        &mut self,
        condition: Value,
        when_true: Value,
        when_false: Value,
    ) -> Value {
        let mask = self.mask(condition);
        self.ins().bitselect(mask, when_true, when_false)
    }

    fn less(&mut self, a: Value, b: Value) -> Value {
        self.ins().fcmp(FloatCC::LessThan, a, b)
    }

    pub fn add(&mut self, a: Value, b: Value) -> Value {
        self.ins().fadd(a, b)
    }

    pub fn sub(&mut self, a: Value, b: Value) -> Value {
        self.ins().fsub(a, b)
    }

    pub fn mul(&mut self, a: Value, b: Value) -> Value {
        self.ins().fmul(a, b)
    }

    pub fn mul_add(&mut self, a: Value, b: Value, c: Value) -> Value {
        self.ins().fma(a, b, c)
    }

    pub fn lerp(&mut self, t: Value, a: Value, b: Value) -> Value {
        let delta = self.sub(b, a);
        self.mul_add(t, delta, a)
    }

    pub(crate) fn min(&mut self, a: Value, b: Value) -> Value {
        let less = self.less(b, a);
        self.select(less, b, a)
    }

    pub(crate) fn max(&mut self, a: Value, b: Value) -> Value {
        let greater = self.ins().fcmp(FloatCC::GreaterThan, b, a);
        self.select(greater, b, a)
    }

    fn sign_bit(&mut self, value: Value) -> Value {
        let flags = self.lane_flags;
        let bits = self.ins().bitcast(I32X4, flags, value);
        let zero = self.ins().iconst(I32, 0);
        let zero = self.ins().splat(I32X4, zero);
        self.ins().icmp(IntCC::SignedLessThan, bits, zero)
    }

    fn nan_or(&mut self, a: Value, b: Value, result: Value) -> Value {
        let unordered = self.ins().fcmp(FloatCC::Unordered, a, b);
        let nan = self.splat(f32::NAN);
        self.select(unordered, nan, result)
    }

    fn ordered_max(&mut self, a: Value, b: Value) -> Value {
        let greater = self.ins().fcmp(FloatCC::GreaterThan, a, b);
        let equal = self.ins().fcmp(FloatCC::Equal, a, b);
        let negative = self.sign_bit(a);
        let positive = self.ins().bnot(negative);
        let equal_positive = self.ins().band(equal, positive);
        let pick = self.ins().bor(greater, equal_positive);
        let result = self.select(pick, a, b);
        self.nan_or(a, b, result)
    }

    fn ordered_min(&mut self, a: Value, b: Value) -> Value {
        let less = self.less(a, b);
        let equal = self.ins().fcmp(FloatCC::Equal, a, b);
        let negative = self.sign_bit(a);
        let equal_negative = self.ins().band(equal, negative);
        let pick = self.ins().bor(less, equal_negative);
        let result = self.select(pick, a, b);
        self.nan_or(a, b, result)
    }

    pub(crate) fn clamp(&mut self, value: Value, low: f32, high: f32) -> Value {
        let low = self.splat(low);
        let high = self.splat(high);
        let raised = self.ordered_max(value, low);
        self.ordered_min(high, raised)
    }

    pub fn vector(&mut self, lanes: [Value; LANES]) -> Value {
        let [first, second, third, fourth] = lanes;
        let vector = self.ins().scalar_to_vector(F32X4, first);
        let vector = self.ins().insertlane(vector, second, 1);
        let vector = self.ins().insertlane(vector, third, 2);
        self.ins().insertlane(vector, fourth, 3)
    }

    pub(crate) fn shuffle(&mut self, a: Value, b: Value, lanes: [u8; LANES]) -> Value {
        let flags = self.lane_flags;
        let a = self.ins().bitcast(I8X16, flags, a);
        let b = self.ins().bitcast(I8X16, flags, b);
        let bytes = lanes.map(|lane| [0, 1, 2, 3].map(|byte| lane * 4 + byte));
        let immediate = self
            .function_builder
            .func
            .dfg
            .immediates
            .push(ConstantData::from(bytes.as_flattened()));
        let shuffled = self.ins().shuffle(a, b, immediate);
        self.ins().bitcast(F32X4, flags, shuffled)
    }

    fn wrap(&mut self, value: Value) -> Value {
        let low = self.ins().f64const(-WRAP_HALF);
        let high = self.ins().f64const(WRAP_HALF);
        let above = self.ins().fcmp(FloatCC::GreaterThanOrEqual, value, low);
        let below = self.ins().fcmp(FloatCC::LessThan, value, high);
        let inside = self.ins().band(above, below);
        let period = self.ins().f64const(WRAP_PERIOD);
        let half = self.ins().f64const(0.5);
        let turns = self.ins().fdiv(value, period);
        let turns = self.ins().fadd(turns, half);
        let turns = self.ins().floor(turns);
        let turns = self.ins().fmul(turns, period);
        let wrapped = self.ins().fsub(value, turns);
        self.ins().select(inside, value, wrapped)
    }

    fn smoothstep(&mut self, t: Value) -> Value {
        let six = self.ins().f32const(6.0);
        let minus_fifteen = self.ins().f32const(-15.0);
        let ten = self.ins().f32const(10.0);
        let inner = self.mul_add(t, six, minus_fifteen);
        let inner = self.mul_add(t, inner, ten);
        let square = self.mul(t, t);
        let cube = self.mul(square, t);
        self.mul(cube, inner)
    }

    pub(crate) fn uniform_axis(&mut self, offset: Value, coordinate: Value) -> UniformAxis {
        let wrapped = self.wrap(coordinate);
        let shifted = self.ins().fadd(wrapped, offset);
        let floor = self.ins().floor(shifted);
        let section = self.ins().fcvt_to_sint_sat(I32, floor);
        let section = self.ins().band_imm_s(section, 0xFF);
        let local = self.ins().fsub(shifted, floor);
        let local = self.ins().fdemote(F32, local);
        let fade = self.smoothstep(local);
        let local = self.ins().splat(F32X4, local);
        let fade = self.ins().splat(F32X4, fade);
        UniformAxis {
            section,
            local,
            fade,
        }
    }

    pub(crate) fn perm(&mut self, base: Value, index: Value) -> Value {
        let flags = self.read_flags;
        let index = self.ins().uextend(I64, index);
        let address = self.ins().iadd(base, index);
        self.ins().uload8(I32, flags, address, 0)
    }

    pub(crate) fn gradients(&mut self, table: Value, hashes: [Value; LANES]) -> [Value; 3] {
        if cfg!(target_arch = "x86_64") {
            self.loaded_gradients(table, hashes)
        } else {
            self.swizzled_gradients(hashes)
        }
    }

    fn swizzled_gradients(&mut self, hashes: [Value; LANES]) -> [Value; 3] {
        let [first, second, third, fourth] = hashes;
        let packed = self.ins().scalar_to_vector(I32X4, first);
        let packed = self.ins().insertlane(packed, second, 1);
        let packed = self.ins().insertlane(packed, third, 2);
        let packed = self.ins().insertlane(packed, fourth, 3);
        let low_bits = self.ins().iconst(I32, 15);
        let low_bits = self.ins().splat(I32X4, low_bits);
        let packed = self.ins().band(packed, low_bits);
        let zeroing = self.ins().iconst(I32, 0x8080_8000);
        let zeroing = self.ins().splat(I32X4, zeroing);
        let indices = self.ins().bor(packed, zeroing);
        let flags = self.lane_flags;
        let indices = self.ins().bitcast(I8X16, flags, indices);
        let one = self.splat(1.0);
        [0, 1, 2].map(|component| {
            let (rows, _) = GRADIENTS.as_chunks::<4>();
            let bytes: Vec<u8> = rows
                .iter()
                .map(|gradient| {
                    gradient
                        .get(component)
                        .map_or(0, |&value| (value + 1.0) as u8)
                })
                .collect();
            let constant = self
                .function_builder
                .func
                .dfg
                .constants
                .insert(ConstantData::from(bytes.as_slice()));
            let table = self.ins().vconst(I8X16, constant);
            let picked = self.ins().swizzle(table, indices);
            let picked = self.ins().bitcast(I32X4, flags, picked);
            let picked = self.ins().fcvt_from_sint(F32X4, picked);
            self.sub(picked, one)
        })
    }

    fn loaded_gradients(&mut self, table: Value, hashes: [Value; LANES]) -> [Value; 3] {
        let flags = self.flags;
        let [first, second, third, fourth] = hashes.map(|hash| {
            let row = self.ins().band_imm_s(hash, 15);
            let row = self.ins().ishl_imm_s(row, 4);
            let row = self.ins().uextend(I64, row);
            let address = self.ins().iadd(table, row);
            self.ins().load(F32X4, flags, address, 0)
        });
        let low_front = self.shuffle(first, second, [0, 4, 1, 5]);
        let low_back = self.shuffle(third, fourth, [0, 4, 1, 5]);
        let high_front = self.shuffle(first, second, [2, 6, 3, 7]);
        let high_back = self.shuffle(third, fourth, [2, 6, 3, 7]);
        [
            self.shuffle(low_front, low_back, [0, 1, 4, 5]),
            self.shuffle(low_front, low_back, [2, 3, 6, 7]),
            self.shuffle(high_front, high_back, [0, 1, 4, 5]),
        ]
    }

    pub(crate) fn not_zero(&mut self, value: Value) -> Value {
        let zero = self.splat(0.0);
        self.ins().fcmp(FloatCC::NotEqual, value, zero)
    }

    pub(crate) fn any_lane(&mut self, mask: Value) -> Value {
        let any = self.ins().vany_true(mask);
        self.ins().uextend(I32, any)
    }

    pub(crate) fn alpha_lerp(&mut self, alpha: Value, low: Value, high: Value) -> Value {
        let blended = self.lerp(alpha, low, high);
        let one = self.splat(1.0);
        let zero = self.splat(0.0);
        let at_one = self.ins().fcmp(FloatCC::Equal, alpha, one);
        let result = self.select(at_one, high, blended);
        let at_zero = self.ins().fcmp(FloatCC::Equal, alpha, zero);
        self.select(at_zero, low, result)
    }

    pub fn pointwise(&mut self, node: &Node, inputs: &[Value]) -> Option<Value> {
        match (node, inputs) {
            (Node::Affine { scale, offset, .. }, &[input]) => {
                let scale = self.splat(*scale);
                Some(if is_positive_zero(*offset) {
                    self.mul(input, scale)
                } else {
                    let offset = self.splat(*offset);
                    self.mul_add(input, scale, offset)
                })
            }
            (
                Node::PiecewiseAffine {
                    neg_scale,
                    pos_scale,
                    offset,
                    ..
                },
                &[input],
            ) => {
                let negative_scale = self.splat(*neg_scale);
                let positive_scale = self.splat(*pos_scale);
                let (negative, positive) = if is_positive_zero(*offset) {
                    (
                        self.mul(input, negative_scale),
                        self.mul(input, positive_scale),
                    )
                } else {
                    let offset = self.splat(*offset);
                    (
                        self.mul_add(input, negative_scale, offset),
                        self.mul_add(input, positive_scale, offset),
                    )
                };
                let zero = self.splat(0.0);
                let below = self.less(input, zero);
                Some(self.select(below, negative, positive))
            }
            (Node::Unary { op, .. }, &[input]) => self.unary(*op, input),
            (Node::Binary { op, .. }, &[a, b]) => self.binary(*op, a, b),
            (Node::Clamp { min, max, .. }, &[input]) => Some(self.clamp(input, *min, *max)),
            (Node::Lerp { .. }, &[alpha, first, second]) => {
                Some(self.alpha_lerp(alpha, first, second))
            }
            (
                Node::RangeChoice {
                    min_inclusive,
                    max_exclusive,
                    ..
                },
                &[input, when_in, when_out],
            ) => {
                let low = self.splat(*min_inclusive);
                let high = self.splat(*max_exclusive);
                let above = self.ins().fcmp(FloatCC::GreaterThanOrEqual, input, low);
                let below = self.less(input, high);
                let inside = self.ins().band(above, below);
                Some(self.select(inside, when_in, when_out))
            }
            (Node::IntervalSelect { thresholds, .. }, &[input, ref arms @ ..]) => {
                self.interval_select(thresholds, input, arms)
            }
            (Node::Spline { spline, .. }, coordinates) => self.spline(&spline.root, coordinates),
            _ => None,
        }
    }

    fn unary(&mut self, op: UnaryOp, input: Value) -> Option<Value> {
        Some(match op {
            UnaryOp::Abs => self.ins().fabs(input),
            UnaryOp::Square => self.mul(input, input),
            UnaryOp::Cube => {
                let square = self.mul(input, input);
                self.mul(square, input)
            }
            UnaryOp::Negate => self.ins().fneg(input),
            UnaryOp::Squeeze => {
                let clamped = self.clamp(input, -1.0, 1.0);
                let two = self.splat(2.0);
                let half = self.ins().fdiv(clamped, two);
                let square = self.mul(clamped, clamped);
                let cube = self.mul(square, clamped);
                let twenty_four = self.splat(24.0);
                let cube_part = self.ins().fdiv(cube, twenty_four);
                self.sub(half, cube_part)
            }
            UnaryOp::Sqrt | UnaryOp::Reciprocal | UnaryOp::Log | UnaryOp::Sign => return None,
        })
    }

    fn binary(&mut self, op: BinaryOp, a: Value, b: Value) -> Option<Value> {
        Some(match op {
            BinaryOp::Add => self.add(a, b),
            BinaryOp::Sub => self.sub(a, b),
            BinaryOp::Mul => self.mul(a, b),
            BinaryOp::Div => self.ins().fdiv(a, b),
            BinaryOp::Min => self.min(a, b),
            BinaryOp::Max => self.max(a, b),
            BinaryOp::Pow => return None,
        })
    }

    fn interval_select(
        &mut self,
        thresholds: &[f32],
        input: Value,
        arms: &[Value],
    ) -> Option<Value> {
        let arm = |emitter: &mut Self, index: usize| match arms.get(index) {
            Some(&value) => value,
            None => emitter.splat(0.0),
        };
        let mut result = arm(self, arms.len().checked_sub(1)?);
        for (index, &threshold) in thresholds.iter().enumerate().rev() {
            let threshold = self.splat(threshold);
            let below = self.less(input, threshold);
            let chosen = arm(self, index);
            result = self.select(below, chosen, result);
        }
        Some(result)
    }

    fn spline(&mut self, spline: &SplineValue, coordinates: &[Value]) -> Option<Value> {
        match spline {
            SplineValue::Constant(value) => Some(self.splat(*value)),
            SplineValue::Multipoint(points) => self.multipoint(points, coordinates),
        }
    }

    fn extended(
        &mut self,
        points: &Multipoint,
        input: Value,
        value: Value,
        index: usize,
    ) -> Option<Value> {
        let derivative = *points.derivatives.get(index)?;
        if derivative == 0.0 {
            return Some(value);
        }
        let derivative = self.splat(derivative);
        let location = self.splat(*points.locations.get(index)?);
        let distance = self.sub(input, location);
        Some(self.mul_add(derivative, distance, value))
    }

    fn multipoint(&mut self, points: &Multipoint, coordinates: &[Value]) -> Option<Value> {
        let input = *coordinates.get(points.coord)?;
        let values = points
            .values
            .iter()
            .map(|value| self.spline(value, coordinates))
            .collect::<Option<Vec<Value>>>()?;
        let at_or_above: Vec<Value> = points
            .locations
            .iter()
            .map(|&location| {
                let location = self.splat(location);
                let below = self.less(input, location);
                self.ins().bnot(below)
            })
            .collect();
        let last = points.locations.len().checked_sub(1)?;
        let below = self.extended(points, input, *values.first()?, 0)?;
        let above = self.extended(points, input, *values.get(last)?, last)?;
        let first_reached = *at_or_above.first()?;
        if last == 0 {
            return Some(self.select(first_reached, above, below));
        }
        let segment = |emitter: &mut Self, index: usize| -> Option<[Value; 6]> {
            Some([
                emitter.splat(*points.locations.get(index)?),
                emitter.splat(*points.locations.get(index + 1)?),
                *values.get(index)?,
                *values.get(index + 1)?,
                emitter.splat(*points.derivatives.get(index)?),
                emitter.splat(*points.derivatives.get(index + 1)?),
            ])
        };
        let [mut x1, mut x2, mut y1, mut y2, mut d1, mut d2] = segment(self, 0)?;
        for index in 1..last {
            let reached = *at_or_above.get(index)?;
            let [next_x1, next_x2, next_y1, next_y2, next_d1, next_d2] = segment(self, index)?;
            x1 = self.select(reached, next_x1, x1);
            x2 = self.select(reached, next_x2, x2);
            y1 = self.select(reached, next_y1, y1);
            y2 = self.select(reached, next_y2, y2);
            d1 = self.select(reached, next_d1, d1);
            d2 = self.select(reached, next_d2, d2);
        }
        let width = self.sub(x2, x1);
        let offset = self.sub(input, x1);
        let t = self.ins().fdiv(offset, width);
        let rise = self.sub(y2, y1);
        let falling = self.ins().fneg(rise);
        let start = self.mul_add(d1, width, falling);
        let negative_end = self.ins().fneg(d2);
        let end = self.mul_add(negative_end, width, rise);
        let one = self.splat(1.0);
        let rest = self.sub(one, t);
        let weight = self.mul(t, rest);
        let bend = self.lerp(t, start, end);
        let line = self.lerp(t, y1, y2);
        let inner = self.mul_add(weight, bend, line);
        let last_reached = *at_or_above.get(last)?;
        let result = self.select(last_reached, above, inner);
        Some(self.select(first_reached, result, below))
    }

    pub(crate) fn plane_axes(&mut self, x: UniformAxis, z: UniformAxis) -> PlaneAxes {
        let one = self.splat(1.0);
        let x_minus_one = self.sub(x.local, one);
        let z_minus_one = self.sub(z.local, one);
        let lanes = [x.local, x_minus_one, z.local, z_minus_one, x.fade, z.fade];
        let [x, x_minus_one, z, z_minus_one, fade_x, fade_z] =
            lanes.map(|lane| self.ins().extractlane(lane, 0));
        PlaneAxes {
            x,
            x_minus_one,
            z,
            z_minus_one,
            fade_x,
            fade_z,
            lanes,
        }
    }

    fn plane_hashes(&mut self, key: PlaneKey, section: Value) -> [Value; 4] {
        let low = self.ins().iadd(key.x_low, section);
        let high = self.ins().iadd(key.x_high, section);
        let low = self.perm(key.perms, low);
        let high = self.perm(key.perms, high);
        let low_near = self.ins().iadd(low, key.z_section);
        let high_near = self.ins().iadd(high, key.z_section);
        let low_far = self.ins().iadd_imm_s(low_near, 1);
        let high_far = self.ins().iadd_imm_s(high_near, 1);
        [low_near, high_near, low_far, high_far].map(|index| self.perm(key.perms, index))
    }

    pub(crate) fn plane(&mut self, key: PlaneKey, axes: PlaneAxes, section: Value) -> Plane {
        let hashes = self.plane_hashes(key, section);
        let corners = [
            (axes.x, axes.z),
            (axes.x_minus_one, axes.z),
            (axes.x, axes.z_minus_one),
            (axes.x_minus_one, axes.z_minus_one),
        ];
        let flags = self.read_flags();
        let mut at = [section; 4];
        let mut slope = [section; 4];
        for ((at, slope), (hash, (x, z))) in at
            .iter_mut()
            .zip(slope.iter_mut())
            .zip(hashes.into_iter().zip(corners))
        {
            let row = self.ins().band_imm_s(hash, 15);
            let row = self.ins().ishl_imm_s(row, 4);
            let row = self.ins().uextend(I64, row);
            let address = self.ins().iadd(key.gradients, row);
            let gradient_x = self.ins().load(F32, flags, address, 0);
            *slope = self.ins().load(F32, flags, address, 4);
            let gradient_z = self.ins().load(F32, flags, address, 8);
            let along_x = self.ins().fmul(gradient_x, x);
            *at = self.ins().fma(gradient_z, z, along_x);
        }
        Plane {
            at: self.plane_lerp(axes.fade_x, axes.fade_z, at),
            slope: self.plane_lerp(axes.fade_x, axes.fade_z, slope),
        }
    }

    pub(crate) fn lane_planes(
        &mut self,
        key: PlaneKey,
        axes: PlaneAxes,
        sections: [Value; LANES],
    ) -> Plane {
        let [first, second, third, fourth] =
            sections.map(|section| self.plane_hashes(key, section));
        let [x, x_minus_one, z, z_minus_one, fade_x, fade_z] = axes.lanes;
        let corners = [
            (x, z),
            (x_minus_one, z),
            (x, z_minus_one),
            (x_minus_one, z_minus_one),
        ];
        let hashes = [
            [first[0], second[0], third[0], fourth[0]],
            [first[1], second[1], third[1], fourth[1]],
            [first[2], second[2], third[2], fourth[2]],
            [first[3], second[3], third[3], fourth[3]],
        ];
        let mut at = [x; 4];
        let mut slope = [x; 4];
        for ((at, slope), (hashes, (x, z))) in at
            .iter_mut()
            .zip(slope.iter_mut())
            .zip(hashes.into_iter().zip(corners))
        {
            let [gradient_x, gradient_y, gradient_z] = self.gradients(key.gradients, hashes);
            let along_x = self.mul(gradient_x, x);
            *at = self.ins().fma(gradient_z, z, along_x);
            *slope = gradient_y;
        }
        Plane {
            at: self.plane_lerp(fade_x, fade_z, at),
            slope: self.plane_lerp(fade_x, fade_z, slope),
        }
    }

    fn plane_lerp(&mut self, fade_x: Value, fade_z: Value, corners: [Value; 4]) -> Value {
        let [near_low, near_high, far_low, far_high] = corners;
        let near = self.lerp(fade_x, near_low, near_high);
        let far = self.lerp(fade_x, far_low, far_high);
        self.lerp(fade_z, near, far)
    }

    fn plane_or_carried(
        &mut self,
        key: PlaneKey,
        axes: PlaneAxes,
        section: Value,
        carried: &[(Value, Plane)],
    ) -> Option<Plane> {
        let done = self.create_block(&[]);
        self.append_param(done, F32);
        self.append_param(done, F32);
        for &(matches, plane) in carried {
            let next = self.create_block(&[]);
            let args = [BlockArg::Value(plane.at), BlockArg::Value(plane.slope)];
            self.ins().brif(matches, done, &args, next, &[]);
            self.enter(next);
        }
        let computed = self.plane(key, axes, section);
        let args = [
            BlockArg::Value(computed.at),
            BlockArg::Value(computed.slope),
        ];
        self.ins().jump(done, &args);
        self.enter(done);
        Some(Plane {
            at: self.param(done, 0)?,
            slope: self.param(done, 1)?,
        })
    }

    pub(crate) fn carried_plane(
        &mut self,
        key: PlaneKey,
        axes: PlaneAxes,
        carry: Carry,
        section: Value,
    ) -> Option<Plane> {
        let is_lower = self.ins().icmp(IntCC::Equal, section, carry.section);
        let above = self.ins().iadd_imm_s(carry.section, 1);
        let is_upper = self.ins().icmp(IntCC::Equal, section, above);
        let carried = [(is_lower, carry.lower), (is_upper, carry.upper)];
        self.plane_or_carried(key, axes, section, &carried)
    }

    pub(crate) fn carried_upper(
        &mut self,
        key: PlaneKey,
        axes: PlaneAxes,
        carry: Carry,
        lower: Value,
        upper: Value,
    ) -> Option<Plane> {
        let is_upper = self.ins().icmp(IntCC::Equal, lower, carry.section);
        self.plane_or_carried(key, axes, upper, &[(is_upper, carry.upper)])
    }

    pub(crate) fn line_sample(&mut self, line: [Value; 4], fudged: Value, fade: Value) -> Value {
        let [lower_at, lower_slope, upper_at, upper_slope] = line;
        let lower = self.ins().fma(lower_slope, fudged, lower_at);
        let one = self.splat(1.0);
        let fudged_above = self.sub(fudged, one);
        let upper = self.ins().fma(upper_slope, fudged_above, upper_at);
        self.lerp(fade, lower, upper)
    }
}

impl LaneEmitter<'_> {
    pub(crate) fn needs_expensive(&mut self, guard: SkipGuard, cheap: Value) -> Option<Value> {
        let SkipRule::Bound { op, cheap: side } = guard.rule else {
            return Some(self.not_zero(cheap));
        };
        let bound = self.splat(guard.bound);
        Some(match (op, side) {
            (BinaryOp::Min, CheapSide::Left) => self.ins().fcmp(FloatCC::GreaterThan, cheap, bound),
            (BinaryOp::Min, CheapSide::Right) => {
                let below = self.less(cheap, bound);
                self.ins().bnot(below)
            }
            (BinaryOp::Max, CheapSide::Left) => self.less(cheap, bound),
            (BinaryOp::Max, CheapSide::Right) => {
                let above = self.ins().fcmp(FloatCC::GreaterThan, cheap, bound);
                self.ins().bnot(above)
            }
            _ => return None,
        })
    }

    pub(crate) fn skipped_value(
        &mut self,
        guard: SkipGuard,
        inputs: &[Value],
        value: Value,
    ) -> Option<Value> {
        let (cheap, fallback) = match (guard.rule, inputs) {
            (
                SkipRule::Bound {
                    cheap: CheapSide::Left,
                    ..
                },
                &[cheap, _],
            ) => (cheap, cheap),
            (
                SkipRule::Bound {
                    cheap: CheapSide::Right,
                    ..
                },
                &[_, cheap],
            ) => (cheap, cheap),
            (SkipRule::Scale, &[cheap, _]) if guard.bound < 0.0 => (cheap, self.ins().fneg(cheap)),
            (SkipRule::Scale, &[cheap, _]) => (cheap, cheap),
            (SkipRule::Lerp, _) => return Some(value),
            _ => return None,
        };
        let needed = self.needs_expensive(guard, cheap)?;
        Some(self.select(needed, value, fallback))
    }

    pub(crate) fn arm_taken(&mut self, choice: &Node, arm: usize, input: Value) -> Option<Value> {
        match choice {
            Node::RangeChoice {
                min_inclusive,
                max_exclusive,
                ..
            } => {
                let low = self.splat(*min_inclusive);
                let high = self.splat(*max_exclusive);
                let above = self.ins().fcmp(FloatCC::GreaterThanOrEqual, input, low);
                let below = self.less(input, high);
                let inside = self.ins().band(above, below);
                Some(if arm == 0 {
                    inside
                } else {
                    self.ins().bnot(inside)
                })
            }
            Node::IntervalSelect { thresholds, .. } => {
                let below = |emitter: &mut Self, index: usize| -> Option<Value> {
                    let threshold = emitter.splat(*thresholds.get(index)?);
                    Some(emitter.less(input, threshold))
                };
                let count = thresholds.len();
                Some(if arm == 0 {
                    below(self, 0)?
                } else if arm == count {
                    let under = below(self, count - 1)?;
                    self.ins().bnot(under)
                } else {
                    let under_previous = below(self, arm - 1)?;
                    let past_previous = self.ins().bnot(under_previous);
                    let under = below(self, arm)?;
                    self.ins().band(past_previous, under)
                })
            }
            _ => None,
        }
    }
}

fn is_positive_zero(value: f32) -> bool {
    value == 0.0 && value.is_sign_positive()
}
