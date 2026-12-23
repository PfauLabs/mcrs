use crate::cell_frame::CellFrame;
use crate::lane_emitter::{LANES, LaneEmitter, PlaneAxes, UniformAxis};
use crate::noise_plane::{Carry, Plane, PlaneKey};
use crate::octave_kernel::{
    AMPLITUDE, FIRST, FREQUENCY, GUARD, NOISE_OFFSET, PERM_OFFSET, SLOT_OFFSET, Y_OFFSET,
};
use crate::skip_guard::SkipGuard;
use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::types::{F32, F32X4, F64, I32, I32X4, I64};
use cranelift_codegen::ir::{Block, BlockArg, FuncRef, InstBuilder, TrapCode, Value};
use cranelift_codegen::isa::TargetFrontendConfig;
use cranelift_frontend::FunctionBuilder;
use mcrs_minecraft_worldgen_density::density_node::Node;

struct OctaveParams {
    perms: Value,
    amplitude: Value,
    y_base: Value,
    guard: Value,
    first: Value,
    slot_offset: Value,
}

struct YRow {
    sections_vector: Value,
    sections: [Value; LANES],
    fudged: Value,
    fade: Value,
    kind: Value,
}

#[derive(Clone, Copy)]
pub(crate) struct Column {
    pub(crate) scratch: Value,
    pub(crate) index: Value,
    pub(crate) x: Value,
    pub(crate) z: Value,
}

#[derive(Clone, Copy)]
pub(crate) struct FlagSlot {
    pub(crate) offset: i64,
    pub(crate) outer: Option<i64>,
}

pub(crate) struct CellEmitter<'f> {
    lanes: LaneEmitter<'f>,
    entry: Block,
    frame: Value,
    perms: Value,
    gradients: Value,
    y_octaves: Value,
    first_group: Value,
    end_group: Value,
    padded_rows: i64,
    column: Option<Column>,
    octave_call: Option<FuncRef>,
}

impl<'f> CellEmitter<'f> {
    pub(crate) fn begin(
        mut builder: FunctionBuilder<'f>,
        padded_rows: i64,
        octave_call: Option<FuncRef>,
    ) -> Option<Self> {
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        let mut lanes = LaneEmitter::new(builder);
        lanes.enter(entry);
        let frame = lanes.param(entry, 0)?;
        let read_flags = lanes.read_flags();
        let flags = lanes.flags();
        let y_octaves = lanes
            .ins()
            .load(I64, read_flags, frame, CellFrame::Y_OCTAVES);
        let perms = lanes.ins().load(I64, read_flags, frame, CellFrame::PERMS);
        let gradients = lanes
            .ins()
            .load(I64, read_flags, frame, CellFrame::GRADIENTS);
        let first_group = lanes.ins().load(I64, flags, frame, CellFrame::FIRST_GROUP);
        let end_group = lanes.ins().load(I64, flags, frame, CellFrame::END_GROUP);
        Some(Self {
            lanes,
            entry,
            frame,
            perms,
            gradients,
            y_octaves,
            first_group,
            end_group,
            padded_rows,
            column: None,
            octave_call,
        })
    }

    pub(crate) fn finish(self, target: TargetFrontendConfig) {
        self.lanes.finish(target);
    }

    pub(crate) fn lanes(&mut self) -> &mut LaneEmitter<'f> {
        &mut self.lanes
    }

    pub(crate) fn padded_rows(&self) -> i64 {
        self.padded_rows
    }

    pub(crate) fn perms(&self) -> Value {
        self.perms
    }

    pub(crate) fn gradients(&self) -> Value {
        self.gradients
    }

    pub(crate) fn y_octaves(&self) -> Value {
        self.y_octaves
    }

    pub(crate) fn octave_call(&self) -> Option<FuncRef> {
        self.octave_call
    }

    fn entry_param(&self, index: usize) -> Option<Value> {
        self.lanes.param(self.entry, index)
    }

    fn frame(&self) -> Value {
        self.frame
    }

    pub(crate) fn first_group(&self) -> Value {
        self.first_group
    }

    pub(crate) fn end_group(&self) -> Value {
        self.end_group
    }

    pub(crate) fn column(&self) -> Option<Column> {
        self.column
    }

    pub(crate) fn load_pointer(&mut self, offset: i32) -> Value {
        let flags = self.lanes.read_flags();
        let frame = self.frame;
        self.lanes.ins().load(I64, flags, frame, offset)
    }

    pub(crate) fn for_columns(
        &mut self,
        body: &mut impl FnMut(&mut Self) -> Option<()>,
    ) -> Option<()> {
        let scratch = self.load_pointer(CellFrame::SCRATCH);
        let pitch = self.load_pointer(CellFrame::PITCH);
        let columns = self.load_pointer(CellFrame::COLUMNS);
        let column_xz = self.load_pointer(CellFrame::COLUMN_XZ);
        let header = self.lanes.create_block(&[]);
        let exit = self.lanes.create_block(&[]);
        self.lanes.append_param(header, I64);
        let zero = self.lanes.ins().iconst(I64, 0);
        self.lanes.ins().jump(header, &[BlockArg::Value(zero)]);
        self.lanes.switch_to(header);
        let index = self.lanes.param(header, 0)?;
        let offset = self.lanes.ins().imul(index, pitch);
        let column_scratch = self.lanes.ins().iadd(scratch, offset);
        let offset = self.lanes.ins().ishl_imm_s(index, 4);
        let address = self.lanes.ins().iadd(column_xz, offset);
        let read_flags = self.lanes.read_flags();
        let x = self.lanes.ins().load(F64, read_flags, address, 0);
        let z = self.lanes.ins().load(F64, read_flags, address, 8);
        let saved = self.column.replace(Column {
            scratch: column_scratch,
            index,
            x,
            z,
        });
        let done = body(self);
        self.column = saved;
        done?;
        let next = self.lanes.ins().iadd_imm_s(index, 1);
        let more = self.lanes.ins().icmp(IntCC::SignedLessThan, next, columns);
        self.lanes
            .ins()
            .brif(more, header, &[BlockArg::Value(next)], exit, &[]);
        self.lanes.seal(header);
        self.lanes.enter(exit);
        Some(())
    }

    pub(crate) fn guarded_loop(
        &mut self,
        guard: Option<i64>,
        body: &mut impl FnMut(&mut Self, Value) -> Option<()>,
    ) -> Option<()> {
        let scratch = self.column?.scratch;
        let header = self.lanes.create_block(&[]);
        let latch = self.lanes.create_block(&[]);
        let exit = self.lanes.create_block(&[]);
        self.lanes.append_param(header, I64);
        self.lanes.append_param(latch, I64);
        let first = self.first_group;
        self.lanes.ins().jump(header, &[BlockArg::Value(first)]);
        self.lanes.switch_to(header);
        let group = self.lanes.param(header, 0)?;
        if let Some(offset) = guard {
            let body_block = self.lanes.create_block(&[]);
            let mask = self.group_mask(scratch, group, offset)?;
            self.lanes
                .ins()
                .brif(mask, body_block, &[], latch, &[BlockArg::Value(group)]);
            self.lanes.enter(body_block);
        }
        body(self, group)?;
        self.lanes.ins().jump(latch, &[BlockArg::Value(group)]);
        self.lanes.enter(latch);
        let group = self.lanes.param(latch, 0)?;
        let next = self.lanes.ins().iadd_imm_s(group, 1);
        let end = self.end_group;
        let more = self.lanes.ins().icmp(IntCC::SignedLessThan, next, end);
        self.lanes
            .ins()
            .brif(more, header, &[BlockArg::Value(next)], exit, &[]);
        self.lanes.seal(header);
        self.lanes.enter(exit);
        Some(())
    }

    fn group_mask(&mut self, scratch: Value, group: Value, offset: i64) -> Option<Value> {
        let offset = i32::try_from(offset).ok()?;
        let flags = self.lanes.flags();
        let bytes = self.lanes.ins().ishl_imm_s(group, 2);
        let address = self.lanes.ins().iadd(scratch, bytes);
        Some(self.lanes.ins().load(I32, flags, address, offset))
    }

    pub(crate) fn group_address(&mut self, group: Value) -> Option<Value> {
        let scratch = self.column?.scratch;
        let bytes = self.lanes.ins().ishl_imm_s(group, 2);
        Some(self.lanes.ins().iadd(scratch, bytes))
    }

    pub(crate) fn store_group_flag(
        &mut self,
        group: Value,
        flag: Value,
        offset: i64,
        outer: Option<i64>,
    ) -> Option<()> {
        let address = self.group_address(group)?;
        let flags = self.lanes.flags();
        let flag = match outer {
            Some(outer) => {
                let held = self
                    .lanes
                    .ins()
                    .load(I32, flags, address, i32::try_from(outer).ok()?);
                self.lanes.ins().band(flag, held)
            }
            None => flag,
        };
        self.lanes
            .ins()
            .store(flags, flag, address, i32::try_from(offset).ok()?);
        Some(())
    }

    pub(crate) fn group_row(&mut self, group: Value) -> Value {
        self.lanes.ins().imul_imm_s(group, LANES as i64)
    }

    fn row_address(&mut self, base: Value, slot: usize, row: Value) -> Option<Value> {
        let start = i64::try_from(slot).ok()?.checked_mul(self.padded_rows)?;
        let index = self.lanes.ins().iadd_imm_s(row, start);
        let bytes = self.lanes.ins().ishl_imm_s(index, 2);
        Some(self.lanes.ins().iadd(base, bytes))
    }

    pub(crate) fn load_slot(&mut self, slot: usize, row: Value) -> Option<Value> {
        let scratch = self.column?.scratch;
        self.load_row(scratch, slot, row)
    }

    pub(crate) fn load_row(&mut self, base: Value, slot: usize, row: Value) -> Option<Value> {
        let address = self.row_address(base, slot, row)?;
        let flags = self.lanes.flags();
        Some(self.lanes.ins().load(F32X4, flags, address, 0))
    }

    pub(crate) fn store_slot(&mut self, value: Value, slot: usize, row: Value) -> Option<()> {
        let scratch = self.column?.scratch;
        let address = self.row_address(scratch, slot, row)?;
        let flags = self.lanes.flags();
        self.lanes.ins().store(flags, value, address, 0);
        Some(())
    }

    pub(crate) fn xz_value(&mut self, slot: usize) -> Option<Value> {
        let column = self.column?.index;
        let inputs = self.load_pointer(CellFrame::XZ_INPUTS);
        let columns = self.load_pointer(CellFrame::COLUMNS);
        let start = self
            .lanes
            .ins()
            .imul_imm_s(columns, i64::try_from(slot).ok()?);
        let index = self.lanes.ins().iadd(start, column);
        let bytes = self.lanes.ins().ishl_imm_s(index, 2);
        let address = self.lanes.ins().iadd(inputs, bytes);
        let flags = self.lanes.flags();
        let value = self.lanes.ins().load(F32, flags, address, 0);
        Some(self.lanes.ins().splat(F32X4, value))
    }

    pub(crate) fn constant(&mut self, value: f32) -> Value {
        self.lanes().splat(value)
    }

    pub(crate) fn need_flag(
        &mut self,
        skip: SkipGuard,
        cheap: Value,
        group: Value,
        slot: FlagSlot,
    ) -> Option<()> {
        let needed = self.lanes().needs_expensive(skip, cheap)?;
        let flag = self.lanes().any_lane(needed);
        self.store_group_flag(group, flag, slot.offset, slot.outer)
    }

    pub(crate) fn arm_flag(
        &mut self,
        choice: &Node,
        arm: usize,
        selector: Value,
        group: Value,
        slot: FlagSlot,
    ) -> Option<()> {
        let taken = self.lanes().arm_taken(choice, arm, selector)?;
        let flag = self.lanes().any_lane(taken);
        self.store_group_flag(group, flag, slot.offset, slot.outer)
    }

    pub(crate) fn pointwise_row(
        &mut self,
        node: &Node,
        inputs: &[Value],
        skip: Option<SkipGuard>,
    ) -> Option<Value> {
        let value = self.lanes().pointwise(node, inputs)?;
        match skip {
            Some(skip) => self.lanes().skipped_value(skip, inputs, value),
            None => Some(value),
        }
    }

    pub(crate) fn blend_alpha(
        &mut self,
        group: Value,
        slot: usize,
        masks: [i64; 2],
        outer: Option<i64>,
    ) -> Option<()> {
        let row = self.group_row(group);
        let mixed = self.load_slot(slot, row)?;
        let half = self.lanes().splat(0.5);
        let shifted = self.lanes().add(mixed, half);
        let alpha = self.lanes().clamp(shifted, 0.0, 1.0);
        self.store_slot(alpha, slot, row)?;
        for (offset, edge) in masks.into_iter().zip([1.0, 0.0]) {
            let alpha = self.load_slot(slot, row)?;
            let edge = self.lanes().splat(edge);
            let away = self.lanes().ins().fcmp(FloatCC::NotEqual, alpha, edge);
            let flag = self.lanes().any_lane(away);
            self.store_group_flag(group, flag, offset, outer)?;
        }
        Some(())
    }

    pub(crate) fn blend_mix(&mut self, group: Value, slots: [usize; 3]) -> Option<()> {
        let [slot, low_slot, high_slot] = slots;
        let row = self.group_row(group);
        let alpha = self.load_slot(slot, row)?;
        let low = self.load_slot(low_slot, row)?;
        let high = self.load_slot(high_slot, row)?;
        let value = self.lanes().alpha_lerp(alpha, low, high);
        self.store_slot(value, slot, row)
    }

    pub(crate) fn store_output(&mut self, out: Value, slot: usize, group: Value) -> Option<()> {
        let column = self.column()?.index;
        let padded_rows = self.padded_rows();
        let row = self.lanes().ins().ishl_imm_s(group, 2);
        let value = self.load_slot(slot, row)?;
        let start = self.lanes().ins().imul_imm_s(column, padded_rows);
        let index = self.lanes().ins().iadd(start, row);
        let bytes = self.lanes().ins().ishl_imm_s(index, 2);
        let address = self.lanes().ins().iadd(out, bytes);
        let flags = self.lanes().flags();
        self.lanes().ins().store(flags, value, address, 0);
        Some(())
    }

    pub(crate) fn call_octave(&mut self, record: usize) -> Option<()> {
        let call = self.octave_call()?;
        let record = self.lanes().ins().iconst(I64, i64::try_from(record).ok()?);
        let frame = self.frame();
        self.lanes().ins().call(call, &[frame, record]);
        Some(())
    }

    pub(crate) fn shared_octave(&mut self) -> Option<()> {
        let record_offset = self.entry_param(1)?;
        let records = self.load_pointer(CellFrame::OCTAVES);
        let flags = self.lanes().read_flags();
        let record = self.lanes().ins().iadd(records, record_offset);
        let frequency = self.lanes().ins().load(F64, flags, record, FREQUENCY);
        let perm_offset = self.lanes().ins().load(I64, flags, record, PERM_OFFSET);
        let y_offset = self.lanes().ins().load(I64, flags, record, Y_OFFSET);
        let amplitude = self.lanes().ins().load(F32, flags, record, AMPLITUDE);
        let first = self.lanes().ins().load(I64, flags, record, FIRST);
        let slot_offset = self.lanes().ins().load(I64, flags, record, SLOT_OFFSET);
        let guard = self.lanes().ins().load(I64, flags, record, GUARD);
        let noise_offset = self.lanes().ins().load(I64, flags, record, NOISE_OFFSET);
        let perms = self.perms();
        let perms = self.lanes().ins().iadd(perms, perm_offset);
        let y_octaves = self.y_octaves();
        let y_base = self.lanes().ins().iadd(y_octaves, y_offset);
        let amplitude = self.lanes().ins().splat(F32X4, amplitude);
        let first = self.lanes().ins().icmp_imm_s(IntCC::NotEqual, first, 0);
        let offsets = self.load_pointer(CellFrame::OFFSETS);
        let offsets = self.lanes().ins().iadd(offsets, noise_offset);
        let offset_x = self.lanes().ins().load(F64, flags, offsets, 0);
        let offset_z = self.lanes().ins().load(F64, flags, offsets, 16);
        let params = OctaveParams {
            perms,
            amplitude,
            y_base,
            guard,
            first,
            slot_offset,
        };
        self.for_columns(&mut |emitter| {
            let column = emitter.column()?;
            let x = emitter.lanes().ins().fmul(column.x, frequency);
            let z = emitter.lanes().ins().fmul(column.z, frequency);
            let x = emitter.lanes().uniform_axis(offset_x, x);
            let z = emitter.lanes().uniform_axis(offset_z, z);
            emitter.octave_body(&params, x, z)
        })
    }

    fn y_row(&mut self, base: Value, row: Value) -> Option<YRow> {
        let rows = i32::try_from(self.padded_rows()).ok()?;
        let [fudged_offset, fade_offset, kind_offset] =
            [8, 12, 16].map(|bytes| rows.checked_mul(bytes));
        let flags = self.lanes().read_flags();
        let bytes = self.lanes().ins().ishl_imm_s(row, 2);
        let address = self.lanes().ins().iadd(base, bytes);
        let sections_vector = self.lanes().ins().load(I32X4, flags, address, 0);
        let sections =
            [0, 1, 2, 3].map(|lane| self.lanes().ins().extractlane(sections_vector, lane));
        let fudged = self
            .lanes()
            .ins()
            .load(F32X4, flags, address, fudged_offset?);
        let fade = self.lanes().ins().load(F32X4, flags, address, fade_offset?);
        let kind = self.lanes().ins().load(I32, flags, address, kind_offset?);
        Some(YRow {
            sections_vector,
            sections,
            fudged,
            fade,
            kind,
        })
    }

    fn octave_body(&mut self, params: &OctaveParams, x: UniformAxis, z: UniformAxis) -> Option<()> {
        let scratch = self.column()?.scratch;
        let gradients = self.gradients();
        let x_low = self.lanes().perm(params.perms, x.section);
        let x_next = self.lanes().ins().iadd_imm_s(x.section, 1);
        let x_high = self.lanes().perm(params.perms, x_next);
        let key = PlaneKey {
            perms: params.perms,
            gradients,
            x_low,
            x_high,
            z_section: z.section,
        };
        let axes = self.lanes().plane_axes(x, z);
        let header = self.lanes().create_block(&[]);
        let latch = self.lanes().create_block(&[]);
        let exit = self.lanes().create_block(&[]);
        for block in [header, latch] {
            self.lanes().append_param(block, I64);
            self.lanes().append_param(block, I32);
            for _ in 0..4 {
                self.lanes().append_param(block, F32);
            }
        }
        let first_group = self.first_group();
        let no_section = self.lanes().ins().iconst(I32, -2);
        let zero = self.lanes().ins().f32const(0.0);
        let start = [first_group, no_section, zero, zero, zero, zero].map(BlockArg::Value);
        self.lanes().ins().jump(header, &start);
        self.lanes().switch_to(header);
        let carried: Vec<Value> = self.lanes().params(header);
        let (&group, carry) = carried.split_first()?;
        let carry = carry_of(carry)?;
        let pass: Vec<BlockArg> = carried.iter().copied().map(BlockArg::Value).collect();
        self.skip_unneeded_group(params.guard, scratch, group, latch, &pass);
        let flags = self.lanes().flags();
        let row = self.lanes().ins().ishl_imm_s(group, 2);
        let y = self.y_row(params.y_base, row)?;
        let line = self.octave_line(key, axes, carry, &y)?;
        let joined: Vec<Value> = self.lanes().params(line);
        let &[
            joined_section,
            joined_lower_at,
            joined_lower_slope,
            joined_upper_at,
            joined_upper_slope,
            line_lower_at,
            line_lower_slope,
            line_upper_at,
            line_upper_slope,
        ] = joined.as_slice()
        else {
            return None;
        };
        let sample = self.lanes().line_sample(
            [
                line_lower_at,
                line_lower_slope,
                line_upper_at,
                line_upper_slope,
            ],
            y.fudged,
            y.fade,
        );
        let bytes = self.lanes().ins().ishl_imm_s(row, 2);
        let bytes = self.lanes().ins().iadd(bytes, params.slot_offset);
        let address = self.lanes().ins().iadd(scratch, bytes);
        let held = self.lanes().ins().load(F32X4, flags, address, 0);
        let zero = self.lanes().splat(0.0);
        let sum = self.lanes().ins().select(params.first, zero, held);
        let value = self.lanes().mul_add(params.amplitude, sample, sum);
        self.lanes().ins().store(flags, value, address, 0);
        let next_carry = [
            group,
            joined_section,
            joined_lower_at,
            joined_lower_slope,
            joined_upper_at,
            joined_upper_slope,
        ]
        .map(BlockArg::Value);
        self.lanes().ins().jump(latch, &next_carry);
        self.lanes().enter(latch);
        let latched: Vec<Value> = self.lanes().params(latch);
        let (&latched_group, rest) = latched.split_first()?;
        let next = self.lanes().ins().iadd_imm_s(latched_group, 1);
        let end = self.end_group();
        let more = self.lanes().ins().icmp(IntCC::SignedLessThan, next, end);
        let mut again = vec![BlockArg::Value(next)];
        again.extend(rest.iter().copied().map(BlockArg::Value));
        self.lanes().ins().brif(more, header, &again, exit, &[]);
        self.lanes().seal(header);
        self.lanes().enter(exit);
        Some(())
    }

    fn skip_unneeded_group(
        &mut self,
        guard: Value,
        scratch: Value,
        group: Value,
        latch: Block,
        pass: &[BlockArg],
    ) {
        let check = self.lanes().create_block(&[]);
        let body = self.lanes().create_block(&[]);
        let guarded = self
            .lanes()
            .ins()
            .icmp_imm_s(IntCC::SignedGreaterThanOrEqual, guard, 0);
        self.lanes().ins().brif(guarded, check, &[], body, &[]);
        self.lanes().enter(check);
        let bytes = self.lanes().ins().ishl_imm_s(group, 2);
        let address = self.lanes().ins().iadd(scratch, bytes);
        let address = self.lanes().ins().iadd(address, guard);
        let flags = self.lanes().flags();
        let mask = self.lanes().ins().load(I32, flags, address, 0);
        self.lanes().ins().brif(mask, body, &[], latch, pass);
        self.lanes().enter(body);
    }

    fn octave_line(
        &mut self,
        key: PlaneKey,
        axes: PlaneAxes,
        carry: Carry,
        y: &YRow,
    ) -> Option<Block> {
        let join = self.lanes().create_block(&[]);
        self.lanes().append_param(join, I32);
        for _ in 0..4 {
            self.lanes().append_param(join, F32);
        }
        for _ in 0..4 {
            self.lanes().append_param(join, F32X4);
        }
        let [first_section, .., last_section] = y.sections;
        let same = self
            .lanes()
            .ins()
            .icmp(IntCC::Equal, first_section, carry.section);
        let uniform = self.lanes().ins().icmp_imm_s(IntCC::Equal, y.kind, 1);
        let hit = self.lanes().ins().band(same, uniform);
        let reuse = self.lanes().create_block(&[]);
        let miss = self.lanes().create_block(&[]);
        self.lanes().ins().brif(hit, reuse, &[], miss, &[]);
        self.lanes().enter(reuse);
        let line = self.splat_line(carry.lower, carry.upper);
        self.jump_join(join, carry.section, carry.lower, carry.upper, line);
        self.lanes().enter(miss);
        let varied = self.lanes().create_block(&[]);
        let uniform_block = self.lanes().create_block(&[]);
        let two = self.lanes().create_block(&[]);
        let run = self.lanes().create_block(&[]);
        let trap = self.lanes().create_block(&[]);
        let last_kind = self.lanes().ins().iconst(I32, 3);
        let kind = self.lanes().ins().umin(y.kind, last_kind);
        let table = self
            .lanes()
            .jump_table(trap, &[varied, uniform_block, two, run]);
        self.lanes().ins().br_table(kind, table);
        self.lanes().enter(trap);
        self.lanes().ins().trap(TrapCode::user(1)?);

        self.lanes().enter(uniform_block);
        let lower = self
            .lanes()
            .carried_plane(key, axes, carry, first_section)?;
        let above = self.lanes().ins().iadd_imm_s(first_section, 1);
        let upper = self
            .lanes()
            .carried_upper(key, axes, carry, first_section, above)?;
        let line = self.splat_line(lower, upper);
        self.jump_join(join, first_section, lower, upper, line);

        self.lanes().enter(two);
        self.two_section_line(key, axes, carry, y, join)?;

        self.lanes().enter(run);
        let lower = self
            .lanes()
            .carried_plane(key, axes, carry, first_section)?;
        let above = y
            .sections
            .map(|section| self.lanes().ins().iadd_imm_s(section, 1));
        let upper = self.lanes().lane_planes(key, axes, above);
        let lower_at = self.lanes().shuffle(upper.at, upper.at, [0, 0, 1, 2]);
        let lower_at = self.lanes().ins().insertlane(lower_at, lower.at, 0);
        let lower_slope = self.lanes().shuffle(upper.slope, upper.slope, [0, 0, 1, 2]);
        let lower_slope = self.lanes().ins().insertlane(lower_slope, lower.slope, 0);
        let carried_lower = self.lane_plane(upper, 2);
        let carried_upper = self.lane_plane(upper, 3);
        let line = [lower_at, lower_slope, upper.at, upper.slope];
        self.jump_join(join, last_section, carried_lower, carried_upper, line);

        self.lanes().enter(varied);
        let lower = self.lanes().lane_planes(key, axes, y.sections);
        let above = y
            .sections
            .map(|section| self.lanes().ins().iadd_imm_s(section, 1));
        let upper = self.lanes().lane_planes(key, axes, above);
        let carried_lower = self.lane_plane(lower, 3);
        let carried_upper = self.lane_plane(upper, 3);
        let line = [lower.at, lower.slope, upper.at, upper.slope];
        self.jump_join(join, last_section, carried_lower, carried_upper, line);

        self.lanes().enter(join);
        Some(join)
    }

    fn two_section_line(
        &mut self,
        key: PlaneKey,
        axes: PlaneAxes,
        carry: Carry,
        y: &YRow,
        join: Block,
    ) -> Option<()> {
        let [first_section, ..] = y.sections;
        let lower = self
            .lanes()
            .carried_plane(key, axes, carry, first_section)?;
        let above = self.lanes().ins().iadd_imm_s(first_section, 1);
        let middle = self
            .lanes()
            .carried_upper(key, axes, carry, first_section, above)?;
        let top_section = self.lanes().ins().iadd_imm_s(first_section, 2);
        let top = self.lanes().plane(key, axes, top_section);
        let [lower_at, lower_slope, middle_at, middle_slope] = self.splat_line(lower, middle);
        let top_at = self.lanes().ins().splat(F32X4, top.at);
        let top_slope = self.lanes().ins().splat(F32X4, top.slope);
        let first = self.lanes().ins().splat(I32X4, first_section);
        let in_first = self
            .lanes()
            .ins()
            .icmp(IntCC::Equal, y.sections_vector, first);
        let in_first = self.lanes().mask(in_first);
        let line = [
            self.lanes().ins().bitselect(in_first, lower_at, middle_at),
            self.lanes()
                .ins()
                .bitselect(in_first, lower_slope, middle_slope),
            self.lanes().ins().bitselect(in_first, middle_at, top_at),
            self.lanes()
                .ins()
                .bitselect(in_first, middle_slope, top_slope),
        ];
        self.jump_join(join, above, middle, top, line);
        Some(())
    }

    fn lane_plane(&mut self, plane: Plane, lane: u8) -> Plane {
        Plane {
            at: self.lanes().ins().extractlane(plane.at, lane),
            slope: self.lanes().ins().extractlane(plane.slope, lane),
        }
    }

    fn splat_line(&mut self, lower: Plane, upper: Plane) -> [Value; 4] {
        [lower.at, lower.slope, upper.at, upper.slope]
            .map(|scalar| self.lanes().ins().splat(F32X4, scalar))
    }

    fn jump_join(
        &mut self,
        join: Block,
        section: Value,
        lower: Plane,
        upper: Plane,
        line: [Value; 4],
    ) {
        let [
            line_lower_at,
            line_lower_slope,
            line_upper_at,
            line_upper_slope,
        ] = line;
        let args = [
            section,
            lower.at,
            lower.slope,
            upper.at,
            upper.slope,
            line_lower_at,
            line_lower_slope,
            line_upper_at,
            line_upper_slope,
        ]
        .map(BlockArg::Value);
        self.lanes().ins().jump(join, &args);
    }
}

fn carry_of(values: &[Value]) -> Option<Carry> {
    let &[section, lower_at, lower_slope, upper_at, upper_slope] = values else {
        return None;
    };
    Some(Carry {
        section,
        lower: Plane {
            at: lower_at,
            slope: lower_slope,
        },
        upper: Plane {
            at: upper_at,
            slope: upper_slope,
        },
    })
}
