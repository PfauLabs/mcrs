use rustc_hash::FxHashSet as HashSet;

use glam::IVec3;
use mcrs_minecraft_block_predicate::provider::UnitFloat;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_core::{Direction, Rotation};
use mcrs_minecraft_random::Random;
use mcrs_minecraft_worldgen_feature::placer::{
    DecoratorBuffers, SetEntry, SetOrder, Site, WorldGenVolume,
};
use mcrs_minecraft_worldgen_feature::tree::TreeDecorator;
use mcrs_voxel::BlockPos;

use crate::provider::StateProvider;
use crate::tree_tables::TreeTables;
#[cfg(test)]
use mcrs_minecraft_block_entity::BEE_MIN_TICKS_IN_HIVE;
use mcrs_minecraft_block_entity::{BeeOccupant, GeneratedBlockEntity};
use mcrs_minecraft_random::shuffle;

const HIVE_SIDES: [Direction; 3] = [Direction::East, Direction::South, Direction::West];

const BEE_NEST_FACING: Direction = Direction::South;

pub struct DecoratorContext<'a, W, S> {
    pub site: Site<'a, W>,
    pub tables: &'a TreeTables,
    pub sink: &'a mut S,
    buffers: &'a mut DecoratorBuffers,
}

pub fn java_set_order(positions: &[BlockPos], order: &mut SetOrder, out: &mut Vec<BlockPos>) {
    sort_java(positions, order);
    out.clear();
    out.extend(order.entries.iter().map(|entry| entry.pos));
}

fn sort_java(positions: &[BlockPos], order: &mut SetOrder) {
    let SetOrder { seen, entries } = order;
    seen.clear();
    entries.clear();
    for &pos in positions {
        if !seen.insert(pos) {
            continue;
        }
        let hash = pos
            .y
            .wrapping_add(pos.z.wrapping_mul(31))
            .wrapping_mul(31)
            .wrapping_add(pos.x) as u32;
        let rank = entries.len();
        entries.push(SetEntry {
            hash: hash ^ (hash >> 16),
            rank,
            pos,
        });
    }
    let mut capacity = 16usize;
    while entries.len() > capacity * 3 / 4 {
        capacity *= 2;
    }
    entries.sort_unstable_by_key(|entry| (entry.hash as usize & (capacity - 1), entry.rank));
}

fn order_by_height(positions: &[BlockPos], order: &mut SetOrder, out: &mut Vec<BlockPos>) {
    sort_java(positions, order);
    for (rank, entry) in order.entries.iter_mut().enumerate() {
        entry.rank = rank;
    }
    order
        .entries
        .sort_unstable_by_key(|entry| (entry.pos.y, entry.rank));
    out.clear();
    out.extend(order.entries.iter().map(|entry| entry.pos));
}

impl<'a, W: WorldGenVolume, S: TreeSink<W>> DecoratorContext<'a, W, S> {
    pub fn new(
        site: &'a mut Site<'_, W>,
        tables: &'a TreeTables,
        sink: &'a mut S,
        logs: &[BlockPos],
        leaves: &[BlockPos],
        roots: &[BlockPos],
        buffers: &'a mut DecoratorBuffers,
    ) -> Self {
        let DecoratorBuffers {
            logs: ordered_logs,
            leaves: ordered_leaves,
            roots: ordered_roots,
            decorations,
            order,
            ..
        } = &mut *buffers;
        order_by_height(logs, order, ordered_logs);
        order_by_height(leaves, order, ordered_leaves);
        order_by_height(roots, order, ordered_roots);
        decorations.clear();
        DecoratorContext {
            site: site.reborrow(),
            tables,
            sink,
            buffers,
        }
    }

    fn is_water_or_water_nearby(&mut self, pos: BlockPos) -> bool {
        let water = &self.site.states.water_states;
        self.site.holds(water, pos)
            || Direction::HORIZONTAL
                .iter()
                .any(|side| self.site.holds(water, pos + side.normal()))
    }

    fn set(&mut self, pos: BlockPos, state: VoxelId) {
        self.buffers.decorations.push(pos);
        self.site.set(pos, state);
    }

    fn place_vine(&mut self, pos: BlockPos, side: Direction) {
        if let Some(state) = by_horizontal(&self.tables.palette.vine_side, side) {
            self.set(pos, state);
        }
    }
    fn take_ground(&mut self) -> Vec<BlockPos> {
        let mut ground = std::mem::take(&mut self.buffers.ground);
        ground.clear();
        let DecoratorBuffers { logs, roots, .. } = &*self.buffers;
        match (logs.first(), roots.first()) {
            (_, None) => ground.extend_from_slice(logs),
            (Some(log), Some(root)) if root.y == log.y => {
                ground.extend_from_slice(logs);
                ground.extend_from_slice(roots);
            }
            _ => ground.extend_from_slice(roots),
        }
        ground
    }

    fn take_shuffled(&mut self, list: fn(&DecoratorBuffers) -> &[BlockPos]) -> Vec<BlockPos> {
        let mut picked = std::mem::take(&mut self.buffers.picked);
        picked.clear();
        picked.extend_from_slice(list(self.buffers));
        shuffle(&mut picked, self.site.rng);
        picked
    }
}

#[derive(Clone, Debug)]
pub struct CompiledTreeDecorator(pub TreeDecorator<StateProvider>);

pub trait TreeSink<W> {
    fn moss_patch(&mut self, site: &mut Site<'_, W>, at: BlockPos);
}

#[cfg(any(test, feature = "test-support"))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NoMoss;

#[cfg(any(test, feature = "test-support"))]
impl<W> TreeSink<W> for NoMoss {
    fn moss_patch(&mut self, _site: &mut Site<'_, W>, _at: BlockPos) {}
}

impl CompiledTreeDecorator {
    pub fn place<W: WorldGenVolume>(&self, ctx: &mut DecoratorContext<W, impl TreeSink<W>>) {
        match &self.0 {
            TreeDecorator::TrunkVine {} => ctx.place_trunk_vines(),
            TreeDecorator::LeaveVine { probability } => ctx.place_leave_vines(probability),
            TreeDecorator::PaleMoss {
                leaves_probability,
                trunk_probability,
                ground_probability,
            } => {
                ctx.place_pale_moss(leaves_probability, trunk_probability, ground_probability);
            }
            TreeDecorator::CreakingHeart { probability } => {
                ctx.place_creaking_heart(probability);
            }
            TreeDecorator::Cocoa { probability } => {
                ctx.place_cocoa(probability);
            }
            TreeDecorator::ShelfMushroom { probability } => {
                ctx.place_shelf_mushrooms(probability);
            }
            TreeDecorator::Beehive { probability } => ctx.place_beehive(probability.0 as f32),
            TreeDecorator::AlterGround { provider } => {
                ctx.alter_ground(provider);
            }
            TreeDecorator::AttachedToLeaves {
                probability,
                exclusion_radius_xz,
                exclusion_radius_y,
                block_provider: provider,
                required_empty_blocks,
                directions,
            } => {
                ctx.attach_to_leaves(
                    probability,
                    provider,
                    [exclusion_radius_xz.0, exclusion_radius_y.0],
                    required_empty_blocks.0,
                    &directions.0,
                );
            }
            TreeDecorator::PlaceOnGround {
                tries,
                radius,
                height,
                block_state_provider: provider,
            } => {
                ctx.place_on_ground(provider, tries.0, [radius.0, height.0]);
            }
            TreeDecorator::AttachedToLogs {
                probability,
                block_provider: provider,
                directions,
            } => {
                ctx.attach_to_logs(probability, provider, &directions.0);
            }
        }
    }
}

const VINE_SIDES: [Direction; 4] = [
    Direction::West,
    Direction::East,
    Direction::North,
    Direction::South,
];

fn by_horizontal(by_side: &[VoxelId; 4], side: Direction) -> Option<VoxelId> {
    Direction::HORIZONTAL
        .iter()
        .zip(by_side)
        .find_map(|(each, &value)| (*each == side).then_some(value))
}

fn exclude_around(excluded: &mut HashSet<BlockPos>, at: BlockPos, radius_xz: i32, radius_y: i32) {
    for x in -radius_xz..=radius_xz {
        for y in -radius_y..=radius_y {
            for z in -radius_xz..=radius_xz {
                excluded.insert(at + IVec3::new(x, y, z));
            }
        }
    }
}

impl<W: WorldGenVolume, S: TreeSink<W>> DecoratorContext<'_, W, S> {
    fn place_trunk_vines(&mut self) {
        let logs = std::mem::take(&mut self.buffers.logs);
        for &pos in &logs {
            for side in VINE_SIDES {
                if self.site.rng.next_i32_bound(3) <= 0 {
                    continue;
                }
                let at = pos + side.normal();
                if self.site.is_air(at) {
                    self.place_vine(at, side.opposite());
                }
            }
        }
        self.buffers.logs = logs;
    }

    fn place_leave_vines(&mut self, probability: &UnitFloat) {
        let leaves = std::mem::take(&mut self.buffers.leaves);
        for &pos in &leaves {
            for side in VINE_SIDES {
                if self.site.rng.next_f32() >= probability.0 as f32 {
                    continue;
                }
                let at = pos + side.normal();
                if self.site.is_air(at) {
                    self.hang_vine(at, side.opposite());
                }
            }
        }
        self.buffers.leaves = leaves;
    }

    fn hang_vine(&mut self, pos: BlockPos, side: Direction) {
        self.place_vine(pos, side);
        let mut cursor = pos + IVec3::NEG_Y;
        let mut left = 4;
        while left > 0 && self.site.is_air(cursor) {
            self.place_vine(cursor, side);
            cursor += IVec3::NEG_Y;
            left -= 1;
        }
    }

    fn place_pale_moss(
        &mut self,
        leaves_probability: &UnitFloat,
        trunk_probability: &UnitFloat,
        ground_probability: &UnitFloat,
    ) {
        let shuffled = self.take_shuffled(|buffers| buffers.logs.as_slice());
        let ground_origin = shuffled.iter().min_by_key(|pos| pos.y).copied();
        self.buffers.picked = shuffled;
        let Some(ground_origin) = ground_origin else {
            return;
        };
        if self.site.rng.next_f32() < ground_probability.0 as f32 {
            self.sink
                .moss_patch(&mut self.site, ground_origin + IVec3::Y);
        }
        let logs = std::mem::take(&mut self.buffers.logs);
        for &pos in &logs {
            if self.site.rng.next_f32() < trunk_probability.0 as f32 {
                let below = pos + IVec3::NEG_Y;
                if self.site.is_air(below) {
                    self.hang_moss(below);
                }
            }
        }
        self.buffers.logs = logs;
        let leaves = std::mem::take(&mut self.buffers.leaves);
        for &pos in &leaves {
            if self.site.rng.next_f32() < leaves_probability.0 as f32 {
                let below = pos + IVec3::NEG_Y;
                if self.site.is_air(below) {
                    self.hang_moss(below);
                }
            }
        }
        self.buffers.leaves = leaves;
    }

    fn place_cocoa(&mut self, probability: &UnitFloat) {
        if self.site.rng.next_f32() >= probability.0 as f32 {
            return;
        }
        let Some(base_y) = self.buffers.logs.first().map(|log| log.y) else {
            return;
        };
        let cocoa = &self.tables.palette.cocoa;
        let logs = std::mem::take(&mut self.buffers.logs);
        for &pos in &logs {
            if pos.y - base_y > 2 {
                continue;
            }
            for side in Direction::HORIZONTAL {
                if self.site.rng.next_f32() > 0.25 {
                    continue;
                }
                let at = pos + side.opposite().normal();
                if !self.site.is_air(at) {
                    continue;
                }
                let age = self.site.rng.next_i32_bound(3) as usize;
                if let Some(state) = cocoa
                    .get(age)
                    .and_then(|by_side| by_horizontal(by_side, side))
                {
                    self.set(at, state);
                }
            }
        }
        self.buffers.logs = logs;
    }

    fn alter_ground(&mut self, provider: &StateProvider) {
        let ground = self.take_ground();
        if let Some(first) = ground.first().copied() {
            for pos in ground.iter().filter(|pos| pos.y == first.y) {
                let pos = *pos;
                for offset in [(-1, -1), (2, -1), (-1, 2), (2, 2)] {
                    self.place_circle(provider, pos + IVec3::new(offset.0, 0, offset.1));
                }
                for _ in 0..5 {
                    let placement = self.site.rng.next_i32_bound(64);
                    let (x, z) = (placement % 8, placement / 8);
                    if x == 0 || x == 7 || z == 0 || z == 7 {
                        self.place_circle(provider, pos + IVec3::new(-3 + x, 0, -3 + z));
                    }
                }
            }
        }
        self.buffers.ground = ground;
    }

    fn place_on_ground(
        &mut self,
        provider: &StateProvider,
        tries: i32,
        [radius, height]: [i32; 2],
    ) {
        let ground = self.take_ground();
        let bounds = ground.first().copied().map(|first| {
            let (mut min_x, mut max_x) = (first.x, first.x);
            let (mut min_z, mut max_z) = (first.z, first.z);
            for pos in ground.iter().filter(|pos| pos.y == first.y) {
                min_x = min_x.min(pos.x);
                max_x = max_x.max(pos.x);
                min_z = min_z.min(pos.z);
                max_z = max_z.max(pos.z);
            }
            (
                BlockPos::new(min_x - radius, first.y - height, min_z - radius),
                BlockPos::new(max_x + radius, first.y + height, max_z + radius),
            )
        });
        self.buffers.ground = ground;
        let Some((min, max)) = bounds else {
            return;
        };
        for _ in 0..tries {
            let pos = BlockPos::new(
                self.site.rng.next_int_between_inclusive(min.x, max.x),
                self.site.rng.next_int_between_inclusive(min.y, max.y),
                self.site.rng.next_int_between_inclusive(min.z, max.z),
            );
            let above = pos + IVec3::Y;
            if (self.site.is_air(above) || self.site.holds(&self.tables.palette.vines, above))
                && self.site.holds(&self.site.states.solid_render, pos)
                && self
                    .site
                    .height(HeightmapName::MotionBlockingNoLeaves, pos.x, pos.z)
                    <= above.y
            {
                let state = provider.state(&mut self.site, above);
                self.set(above, state);
            }
        }
    }

    fn attach_to_leaves(
        &mut self,
        probability: &UnitFloat,
        provider: &StateProvider,
        [exclusion_radius_xz, exclusion_radius_y]: [i32; 2],
        required_empty_blocks: i32,
        directions: &[Direction],
    ) {
        let mut excluded = std::mem::take(&mut self.buffers.excluded);
        excluded.clear();
        let leaves = self.take_shuffled(|buffers| buffers.leaves.as_slice());
        for &leaf in &leaves {
            let Some(&side) =
                directions.get(self.site.rng.next_i32_bound(directions.len() as i32) as usize)
            else {
                continue;
            };
            let at = leaf + side.normal();
            if excluded.contains(&at)
                || self.site.rng.next_f32() >= probability.0 as f32
                || !(1..=required_empty_blocks)
                    .all(|distance| self.site.is_air(leaf + side.normal() * distance))
            {
                continue;
            }
            exclude_around(&mut excluded, at, exclusion_radius_xz, exclusion_radius_y);
            let state = provider.state(&mut self.site, at);
            self.set(at, state);
        }
        self.buffers.picked = leaves;
        self.buffers.excluded = excluded;
    }

    fn place_creaking_heart(&mut self, probability: &UnitFloat) {
        if self.buffers.logs.is_empty() || self.site.rng.next_f32() >= probability.0 as f32 {
            return;
        }
        let shuffled = self.take_shuffled(|buffers| buffers.logs.as_slice());
        let target = shuffled.iter().copied().find(|pos| {
            Direction::ALL.iter().all(|side| {
                self.site
                    .holds(&self.tables.states.logs, *pos + side.normal())
            })
        });
        self.buffers.picked = shuffled;
        if let Some(pos) = target {
            self.set(pos, self.tables.palette.creaking_heart);
        }
    }

    fn attach_to_logs(
        &mut self,
        probability: &UnitFloat,
        provider: &StateProvider,
        directions: &[Direction],
    ) {
        let logs = self.take_shuffled(|buffers| buffers.logs.as_slice());
        for &log in &logs {
            let Some(&side) =
                directions.get(self.site.rng.next_i32_bound(directions.len() as i32) as usize)
            else {
                continue;
            };
            let at = log + side.normal();
            if self.site.rng.next_f32() <= probability.0 as f32 && self.site.is_air(at) {
                let state = provider.state(&mut self.site, at);
                self.set(at, state);
            }
        }
        self.buffers.picked = logs;
    }

    fn place_shelf_mushrooms(&mut self, probability: &UnitFloat) {
        if self.site.rng.next_f32() >= probability.0 as f32 {
            return;
        }
        let (Some(&first), Some(&last)) = (self.buffers.logs.first(), self.buffers.logs.last())
        else {
            return;
        };
        if first.y == last.y {
            self.place_mushrooms_on_fallen_log(first, last);
        } else {
            self.place_mushrooms_on_standing_tree(first.y);
        }
    }

    fn hang_moss(&mut self, pos: BlockPos) {
        let [hanging, tip] = self.tables.palette.pale_hanging_moss;
        let mut cursor = pos;
        while self.site.is_air(cursor + IVec3::NEG_Y) && self.site.rng.next_f32() >= 0.5 {
            self.set(cursor, hanging);
            cursor += IVec3::NEG_Y;
        }
        self.set(cursor, tip);
    }

    fn place_circle(&mut self, provider: &StateProvider, centre: BlockPos) {
        for x in -2..=2i32 {
            for z in -2..=2i32 {
                if x.abs() == 2 && z.abs() == 2 {
                    continue;
                }
                let column = centre + IVec3::new(x, 0, z);
                for dy in (-3..=2).rev() {
                    let cursor = column + IVec3::new(0, dy, 0);
                    if let Some(state) = provider.optional_state(&mut self.site, cursor) {
                        self.set(cursor, state);
                        break;
                    }
                    if !self.site.is_air(cursor) && dy < 0 {
                        break;
                    }
                }
            }
        }
    }

    fn place_beehive(&mut self, probability: f32) {
        let (Some(&lowest_log), Some(&highest_log)) =
            (self.buffers.logs.first(), self.buffers.logs.last())
        else {
            return;
        };
        if self.site.rng.next_f32() >= probability {
            return;
        }
        let hive_y = if let Some(lowest_leaf) = self.buffers.leaves.first() {
            (lowest_leaf.y - 1).max(lowest_log.y + 1)
        } else {
            (lowest_log.y + 1 + self.site.rng.next_i32_bound(3)).min(highest_log.y)
        };
        let mut sides = std::mem::take(&mut self.buffers.picked);
        sides.clear();
        sides.extend(
            self.buffers
                .logs
                .iter()
                .filter(|pos| pos.y == hive_y)
                .flat_map(|pos| HIVE_SIDES.iter().map(move |side| *pos + side.normal())),
        );
        let hive = if sides.is_empty() {
            None
        } else {
            shuffle(&mut sides, self.site.rng);
            sides.iter().copied().find(|pos| {
                self.site.is_air(*pos) && self.site.is_air(*pos + BEE_NEST_FACING.normal())
            })
        };
        self.buffers.picked = sides;
        let Some(hive) = hive else {
            return;
        };
        self.set(hive, self.tables.palette.bee_nest);
        let occupants = 2 + self.site.rng.next_i32_bound(2);
        let bees = (0..occupants)
            .map(|_| BeeOccupant::bee(self.site.rng.next_i32_bound(599)))
            .collect();
        self.site.add_block_entity(GeneratedBlockEntity::Beehive {
            x: hive.x,
            y: hive.y,
            z: hive.z,
            bees,
        });
    }

    fn place_mushrooms_on_standing_tree(&mut self, base_y: i32) {
        let first = Direction::HORIZONTAL
            .get(self.site.rng.next_i32_bound(4) as usize)
            .copied()
            .unwrap_or(Direction::North);
        let sides = [first, Rotation::Clockwise90.rotate(first)];
        let logs = std::mem::take(&mut self.buffers.logs);
        for &log in &logs {
            if !(1..=4).contains(&(log.y - base_y)) {
                continue;
            }
            for side in sides {
                if self.site.rng.next_f32() > 0.25 {
                    continue;
                }
                let at = log + side.normal();
                if !self.replaceable_with_shelf_mushroom(at)
                    || self
                        .site
                        .holds(&self.tables.palette.shelf_mushrooms, at + IVec3::NEG_Y)
                {
                    continue;
                }
                self.place_shelf_mushroom(at, side);
                break;
            }
        }
        self.buffers.logs = logs;
    }

    fn place_mushrooms_on_fallen_log(&mut self, first: BlockPos, last: BlockPos) {
        let sides = if first.x != last.x {
            [Direction::North, Direction::South]
        } else {
            [Direction::East, Direction::West]
        };
        let logs = std::mem::take(&mut self.buffers.logs);
        for &log in &logs {
            for side in sides {
                if self.site.rng.next_f32() > 0.25 {
                    continue;
                }
                let at = log + side.normal();
                if self.replaceable_with_shelf_mushroom(at)
                    && !self.shelf_mushroom_beside(at)
                    && !self.shelf_mushroom_beside(log)
                {
                    self.place_shelf_mushroom(at, side);
                }
            }
        }
        self.buffers.logs = logs;
    }

    fn replaceable_with_shelf_mushroom(&mut self, pos: BlockPos) -> bool {
        self.site.holds(&self.site.states.replaceable, pos) && !self.is_water_or_water_nearby(pos)
    }

    fn shelf_mushroom_beside(&mut self, pos: BlockPos) -> bool {
        Direction::HORIZONTAL.iter().any(|side| {
            self.site
                .holds(&self.tables.palette.shelf_mushrooms, pos + side.normal())
        })
    }

    fn place_shelf_mushroom(&mut self, pos: BlockPos, facing: Direction) {
        let age = self.site.rng.next_i32_bound(2) as usize;
        if let Some(state) = self
            .tables
            .palette
            .shelf_mushroom
            .get(age)
            .and_then(|by_side| by_horizontal(by_side, facing))
        {
            self.set(pos, state);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::tree_tables::LeafDistances;
    use mcrs_minecraft_worldgen_feature::placer::mask_of;
    use std::collections::HashMap;

    #[test]
    fn the_decorator_lists_start_from_java_s_set_order() {
        let line: Vec<BlockPos> = (0..5).map(|i| BlockPos::new(100 + i, 64, -37)).collect();
        let mut order = SetOrder::default();
        let mut ordered = Vec::new();
        super::java_set_order(&line, &mut order, &mut ordered);
        assert_eq!(
            ordered.iter().map(|pos| pos.x).collect::<Vec<i32>>(),
            vec![100, 104, 103, 102, 101]
        );

        let mut trunk = Vec::new();
        for y in 64..70 {
            for dx in 0..2 {
                for dz in 0..2 {
                    trunk.push(BlockPos::new(dx, y, dz));
                    trunk.push(BlockPos::new(dx, y, dz));
                }
            }
        }
        super::java_set_order(&trunk, &mut order, &mut ordered);
        assert_eq!(
            ordered.len(),
            24,
            "the set deduplicates what a placer revisits"
        );
        assert_eq!(
            ordered
                .iter()
                .filter(|pos| pos.y == 65)
                .map(|pos| (pos.x, pos.z))
                .collect::<Vec<(i32, i32)>>(),
            vec![(0, 1), (1, 0), (1, 1), (0, 0)]
        );
    }

    use mcrs_minecraft_random::worldgen::WorldgenRandom;

    use super::*;
    use crate::tree_tables::TreePalette;
    use crate::trunk::TreeStates;
    use mcrs_minecraft_worldgen_feature::placer::BoxRegion;
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, WorldStates};
    use mcrs_minecraft_worldgen_fixtures::AIR;

    const LOG: VoxelId = VoxelId(1);
    const DIRT: VoxelId = VoxelId(3);
    const WATER: VoxelId = VoxelId(4);
    const VINE: VoxelId = VoxelId(5);
    const MOSS_MID: VoxelId = VoxelId(6);
    const MOSS_TIP: VoxelId = VoxelId(7);
    const NEST: VoxelId = VoxelId(8);
    const HEART: VoxelId = VoxelId(9);
    const GRASS: VoxelId = VoxelId(60);

    fn palette() -> TreePalette {
        let cocoa = std::array::from_fn(|age| {
            std::array::from_fn(|facing| VoxelId(10 + (age * 4 + facing) as u16))
        });
        let shelf_mushroom = std::array::from_fn(|age| {
            std::array::from_fn(|facing| VoxelId(30 + (age * 4 + facing) as u16))
        });
        TreePalette {
            vines: mask_of([VINE, VoxelId(50), VoxelId(51), VoxelId(52), VoxelId(53)]),
            shelf_mushrooms: mask_of(30..38u16),
            vine_side: [VoxelId(50), VoxelId(51), VoxelId(52), VoxelId(53)],
            bee_nest: NEST,
            cocoa,
            shelf_mushroom,
            pale_hanging_moss: [MOSS_MID, MOSS_TIP],
            creaking_heart: HEART,
        }
    }

    fn rng() -> WorldgenRandom {
        WorldgenRandom::new(0x7bee_5eed)
    }

    fn trunk(from: i32, to: i32) -> Vec<BlockPos> {
        (from..=to).map(|y| BlockPos::new(0, y, 0)).collect()
    }

    struct Placed {
        volume: BoxRegion,
        block_entities: Vec<GeneratedBlockEntity>,
    }

    fn decorator(json: &str, provider: Option<StateProvider>) -> CompiledTreeDecorator {
        let proto: TreeDecorator = serde_json::from_str(json).unwrap();
        CompiledTreeDecorator(
            proto
                .map_provider(|_| provider.clone().ok_or("the decorator needs a provider"))
                .unwrap(),
        )
    }

    fn place(
        decorator: &CompiledTreeDecorator,
        logs: Vec<BlockPos>,
        leaves: Vec<BlockPos>,
        world: impl IntoIterator<Item = ((i32, i32, i32), VoxelId)>,
        mut expected: impl FnMut(&mut WorldgenRandom),
    ) -> Placed {
        let tables = TreeTables {
            states: TreeStates {
                logs: mask_of([LOG]),
                ..TreeStates::default()
            },
            palette: palette(),
            leaf_distance: LeafDistances::default(),
            survive: HashMap::default(),
        };
        let mut volume = BoxRegion::arena_with(world);
        volume.world = WorldStates {
            air_states: mask_of([AIR]),
            replaceable: mask_of([AIR]),
            solid_render: mask_of([DIRT, LOG]),
            water_states: mask_of([WATER]),
            ..WorldStates::default()
        };
        let mut sink = NoMoss;
        let mut actual = rng();
        {
            let world = volume.world.clone();
            let mut denied = DeniedAccesses::default();
            let mut site = Site {
                volume: &mut volume,
                states: &world,
                denied: &mut denied,
                rng: &mut actual,
            };
            let mut buffers = DecoratorBuffers::default();
            let mut ctx = DecoratorContext::new(
                &mut site,
                &tables,
                &mut sink,
                &logs,
                &leaves,
                &[],
                &mut buffers,
            );
            decorator.place(&mut ctx);
        }
        let mut replay = rng();
        expected(&mut replay);
        assert_eq!(actual, replay, "draw sequence");
        let block_entities = std::mem::take(&mut volume.block_entities);
        Placed {
            volume,
            block_entities,
        }
    }

    #[test]
    fn trunk_vine_draws_four_per_log_whatever_it_finds() {
        let placed = place(
            &decorator(r#"{"type":"minecraft:trunk_vine"}"#, None),
            trunk(64, 66),
            Vec::new(),
            [((-1, 64, 0), DIRT)],
            |replay| {
                for _ in 0..3 * 4 {
                    replay.next_i32_bound(3);
                }
            },
        );
        assert!(
            placed
                .volume
                .writes
                .iter()
                .all(|(_, state)| (50..54).contains(&state.0)),
            "only vines are written"
        );
    }

    #[test]
    fn leave_vine_hangs_at_most_five_deep() {
        let placed = place(
            &decorator(r#"{"type":"minecraft:leave_vine","probability":1.0}"#, None),
            Vec::new(),
            vec![BlockPos::new(0, 70, 0)],
            [],
            |replay| {
                for _ in 0..4 {
                    replay.next_f32();
                }
            },
        );
        let hanging: Vec<i32> = placed
            .volume
            .writes
            .iter()
            .filter(|(pos, _)| pos.x == -1 && pos.z == 0)
            .map(|(pos, _)| pos.y)
            .collect();
        assert_eq!(hanging, [70, 69, 68, 67, 66]);
    }

    #[test]
    fn beehive_always_spends_its_occupant_draws() {
        let mut expected_bees = 0;
        let placed = place(
            &decorator(r#"{"type":"minecraft:beehive","probability":1.0}"#, None),
            trunk(64, 68),
            vec![BlockPos::new(1, 68, 0)],
            [],
            |replay| {
                replay.next_f32();
                replay.next_i32_bound(3);
                replay.next_i32_bound(2);
                let occupants = 2 + replay.next_i32_bound(2);
                expected_bees = occupants;
                for _ in 0..occupants {
                    replay.next_i32_bound(599);
                }
            },
        );

        let [GeneratedBlockEntity::Beehive { x, y, z, bees }] = &placed.block_entities[..] else {
            panic!("one hive, got {:?}", placed.block_entities);
        };
        assert_eq!(bees.len() as i32, expected_bees);
        assert!(bees.iter().all(|bee| (0..599).contains(&bee.ticks_in_hive)
            && bee.min_ticks_in_hive == BEE_MIN_TICKS_IN_HIVE));
        assert_eq!(placed.volume.voxel_in_area(BlockPos::new(*x, *y, *z)), NEST);
        assert_eq!(*y, 67, "one below the lowest leaf");
    }

    #[test]
    fn beehive_draws_its_height_when_the_tree_has_no_leaves() {
        place(
            &decorator(r#"{"type":"minecraft:beehive","probability":1.0}"#, None),
            trunk(64, 68),
            Vec::new(),
            [],
            |replay| {
                replay.next_f32();
                replay.next_i32_bound(3);
                replay.next_i32_bound(3);
                replay.next_i32_bound(2);
                let occupants = 2 + replay.next_i32_bound(2);
                for _ in 0..occupants {
                    replay.next_i32_bound(599);
                }
            },
        );
    }

    #[test]
    fn beehive_spends_nothing_on_a_tree_with_no_logs() {
        let placed = place(
            &decorator(r#"{"type":"minecraft:beehive","probability":1.0}"#, None),
            Vec::new(),
            vec![BlockPos::new(0, 70, 0)],
            [],
            |_| {},
        );
        assert!(placed.block_entities.is_empty());
    }

    #[test]
    fn place_on_ground_draws_three_per_try_and_the_provider_only_where_it_writes() {
        let ground: Vec<((i32, i32, i32), VoxelId)> = (-1..=1)
            .flat_map(|x| (-1..=1).map(move |z| ((x, 63, z), DIRT)))
            .collect();
        let mut volume_writes = 0;
        let placed = place(
            &decorator(
                r#"{"type":"minecraft:place_on_ground","tries":8,"radius":1,"height":1,"block_state_provider":{"type":"minecraft:simple","state":"minecraft:x"}}"#,
                Some(StateProvider::Simple(GRASS)),
            ),
            trunk(64, 66),
            Vec::new(),
            ground,
            |replay| {
                for _ in 0..8 {
                    replay.next_int_between_inclusive(-1, 1);
                    replay.next_int_between_inclusive(63, 65);
                    replay.next_int_between_inclusive(-1, 1);
                }
            },
        );
        for (pos, state) in &placed.volume.writes {
            assert_eq!(*state, GRASS);
            assert_eq!(pos.y, 64, "grass sits one above the solid block it found");
            volume_writes += 1;
        }
        assert!(volume_writes > 0, "the tries must land somewhere");
    }

    #[test]
    fn cocoa_draws_the_age_only_where_it_writes() {
        let placed = place(
            &decorator(r#"{"type":"minecraft:cocoa","probability":1.0}"#, None),
            trunk(64, 66),
            Vec::new(),
            [((0, 64, -1), DIRT), ((0, 64, 1), DIRT)],
            |replay| {
                replay.next_f32();
                for log_y in 64..=66 {
                    for facing in 0..4 {
                        let blocked = log_y == 64 && (facing == 0 || facing == 2);
                        if replay.next_f32() <= 0.25 && !blocked {
                            replay.next_i32_bound(3);
                        }
                    }
                }
            },
        );
        assert!(
            placed
                .volume
                .writes
                .iter()
                .all(|(_, state)| (10..22).contains(&state.0))
        );
    }

    #[test]
    fn attached_to_logs_draws_a_side_then_a_chance_for_every_log() {
        let placed = place(
            &decorator(
                r#"{"type":"minecraft:attached_to_logs","probability":1.0,"block_provider":{"type":"minecraft:simple","state":"minecraft:x"},"directions":["north","south"]}"#,
                Some(StateProvider::Simple(GRASS)),
            ),
            trunk(64, 66),
            Vec::new(),
            [],
            |replay| {
                for _ in 0..2 {
                    replay.next_i32_bound(3);
                }
                for _ in 0..3 {
                    replay.next_i32_bound(2);
                    replay.next_f32();
                }
            },
        );
        assert_eq!(placed.volume.writes.len(), 3);
    }

    #[test]
    fn attached_to_leaves_skips_the_chance_draw_inside_the_exclusion_box() {
        let leaves: Vec<BlockPos> = (0..3).map(|z| BlockPos::new(0, 70, z)).collect();
        let placed = place(
            &decorator(
                r#"{"type":"minecraft:attached_to_leaves","probability":1.0,"exclusion_radius_xz":2,"exclusion_radius_y":2,"block_provider":{"type":"minecraft:simple","state":"minecraft:x"},"required_empty_blocks":1,"directions":["down"]}"#,
                Some(StateProvider::Simple(GRASS)),
            ),
            Vec::new(),
            leaves,
            [],
            |replay| {
                for _ in 0..2 {
                    replay.next_i32_bound(3);
                }
                replay.next_i32_bound(1);
                replay.next_f32();
                for _ in 0..2 {
                    replay.next_i32_bound(1);
                }
            },
        );
        assert_eq!(
            placed.volume.writes.len(),
            1,
            "the first leaf blacklists the box the other two would land in"
        );
    }

    #[test]
    fn shelf_mushroom_picks_two_perpendicular_sides_once_per_tree() {
        let placed = place(
            &decorator(
                r#"{"type":"minecraft:shelf_mushroom","probability":1.0}"#,
                None,
            ),
            trunk(64, 67),
            Vec::new(),
            [],
            |replay| {
                replay.next_f32();
                replay.next_i32_bound(4);
                for _ in 0..3 {
                    for _ in 0..2 {
                        if replay.next_f32() <= 0.25 {
                            replay.next_i32_bound(2);
                            break;
                        }
                    }
                }
            },
        );
        assert!(
            placed
                .volume
                .writes
                .iter()
                .all(|(pos, state)| (64..68).contains(&pos.y) && (30..38).contains(&state.0))
        );
    }

    #[test]
    fn creaking_heart_shuffles_then_takes_the_first_fully_buried_log() {
        let buried: Vec<((i32, i32, i32), VoxelId)> = [
            (0, 64, 0),
            (0, 66, 0),
            (1, 65, 0),
            (-1, 65, 0),
            (0, 65, 1),
            (0, 65, -1),
        ]
        .into_iter()
        .map(|pos| (pos, LOG))
        .collect();
        let placed = place(
            &decorator(
                r#"{"type":"minecraft:creaking_heart","probability":1.0}"#,
                None,
            ),
            trunk(64, 66),
            Vec::new(),
            buried,
            |replay| {
                replay.next_f32();
                for _ in 0..2 {
                    replay.next_i32_bound(3);
                }
            },
        );
        assert_eq!(placed.volume.writes, [(BlockPos::new(0, 65, 0), HEART)]);
    }

    #[test]
    fn alter_ground_draws_five_placements_after_its_four_circles() {
        let placed = place(
            &decorator(
                r#"{"type":"minecraft:alter_ground","provider":{"type":"minecraft:simple","state":"minecraft:x"}}"#,
                Some(StateProvider::Simple(DIRT)),
            ),
            trunk(64, 66),
            Vec::new(),
            [],
            |replay| {
                for _ in 0..5 {
                    replay.next_i32_bound(64);
                }
            },
        );
        assert!(
            placed.volume.writes.len() >= 4 * 21 && placed.volume.writes.len() % 21 == 0,
            "a simple provider never declines, so every circle writes all 21 of its cells: {}",
            placed.volume.writes.len()
        );
    }

    #[test]
    fn pale_moss_shuffles_the_logs_then_walks_both_lists() {
        let placed = place(
            &decorator(
                r#"{"type":"minecraft:pale_moss","leaves_probability":1.0,"trunk_probability":0.0,"ground_probability":0.0}"#,
                None,
            ),
            trunk(64, 66),
            vec![BlockPos::new(0, 67, 0)],
            [((0, 65, 0), LOG)],
            |replay| {
                replay.next_i32_bound(3);
                replay.next_i32_bound(2);
                replay.next_f32();
                for _ in 0..3 {
                    replay.next_f32();
                }
                replay.next_f32();
            },
        );
        assert_eq!(
            placed.volume.writes,
            [(BlockPos::new(0, 66, 0), MOSS_TIP)],
            "the log below stops the hanger at once"
        );
    }
}
