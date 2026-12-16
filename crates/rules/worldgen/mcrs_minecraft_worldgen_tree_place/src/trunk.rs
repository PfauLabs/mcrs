use mcrs_minecraft_trig::Sine;
use rustc_hash::FxHashMap as HashMap;

use glam::IVec3;
use mcrs_minecraft_block_predicate::provider::UnitFloat;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_codec::Bounded;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_value_provider::IntProvider;
use mcrs_minecraft_worldgen_feature::placer::{
    FoliageAttachment, Site, StateMask, TreeBuffers, TrunkFootprint, WorldGenVolume,
};
use mcrs_minecraft_worldgen_feature::tree::{TrunkPlacer, UniformIntRange};

use crate::provider::StateProvider;

pub use mcrs_minecraft_core::Axis;
use mcrs_voxel::BlockPos;

pub fn all_shuffled(rng: &mut WorldgenRandom) -> [Direction; 6] {
    let mut faces = Direction::ALL;
    mcrs_minecraft_random::shuffle(&mut faces, rng);
    faces
}

#[derive(Clone, Debug, Default)]
pub struct TreeStates {
    pub valid_tree_pos: StateMask,
    pub logs: StateMask,
    pub air_or_leaves: StateMask,
    pub persistent: StateMask,
    pub axis: HashMap<u16, [VoxelId; 3]>,
    pub waterlogged: HashMap<u16, [VoxelId; 2]>,
}

impl TreeStates {
    pub fn with_axis(&self, state: VoxelId, axis: Axis) -> VoxelId {
        match (self.axis.get(&state.0), axis) {
            (Some(&[x, _, _]), Axis::X) => x,
            (Some(&[_, y, _]), Axis::Y) => y,
            (Some(&[_, _, z]), Axis::Z) => z,
            (None, _) => state,
        }
    }

    pub fn with_waterlogged(&self, state: VoxelId, waterlogged: bool) -> VoxelId {
        match self.waterlogged.get(&state.0) {
            Some(&[_, wet]) if waterlogged => wet,
            Some(&[dry, _]) => dry,
            None => state,
        }
    }
}

pub struct TreeContext<'a> {
    states: &'a TreeStates,
    trunk_provider: &'a StateProvider,
    foliage_provider: &'a StateProvider,
    below_trunk_provider: &'a StateProvider,
    buffers: &'a mut TreeBuffers,
}

impl<'a> TreeContext<'a> {
    pub(crate) fn new(
        states: &'a TreeStates,
        trunk_provider: &'a StateProvider,
        foliage_provider: &'a StateProvider,
        below_trunk_provider: &'a StateProvider,
        buffers: &'a mut TreeBuffers,
    ) -> Self {
        buffers.logs.clear();
        buffers.leaves.clear();
        buffers.leaf_set.clear();
        buffers.roots.clear();
        buffers.attachments.clear();
        buffers.branch_bases.clear();
        buffers.root_path.clear();
        TreeContext {
            states,
            trunk_provider,
            foliage_provider,
            below_trunk_provider,
            buffers,
        }
    }

    pub(crate) fn attach(&mut self, attachment: FoliageAttachment) {
        self.buffers.attachments.push(attachment);
    }

    fn attach_branch(&mut self, attachment: FoliageAttachment, branch_base: i32) {
        self.attach(attachment);
        self.buffers.branch_bases.push(branch_base);
    }

    pub(crate) fn attachment_count(&self) -> usize {
        self.buffers.attachments.len()
    }

    pub(crate) fn attachment(&self, index: usize) -> Option<FoliageAttachment> {
        self.buffers.attachments.get(index).copied()
    }

    fn branch_base(&self, index: usize) -> Option<i32> {
        self.buffers.branch_bases.get(index).copied()
    }

    fn keep_branches(&mut self, keep: impl Fn(i32) -> bool) {
        let TreeBuffers {
            attachments,
            branch_bases,
            ..
        } = &mut *self.buffers;
        let mut kept = branch_bases.iter().map(|&branch_base| keep(branch_base));
        attachments.retain(|_| kept.next().unwrap_or(false));
    }

    pub(crate) fn root_candidate_count(&self) -> usize {
        self.buffers.root_path.len()
    }

    pub(crate) fn root_candidate(&self, index: usize) -> Option<BlockPos> {
        self.buffers.root_path.get(index).copied()
    }

    pub(crate) fn push_root_candidate(&mut self, pos: BlockPos) {
        self.buffers.root_path.push(pos);
    }

    pub(crate) fn is_valid_tree_pos<W: WorldGenVolume>(
        &self,
        site: &mut Site<'_, W>,
        pos: BlockPos,
    ) -> bool {
        site.holds(&self.states.valid_tree_pos, pos)
    }

    pub(crate) fn is_air_or_leaves<W: WorldGenVolume>(
        &self,
        site: &mut Site<'_, W>,
        pos: BlockPos,
    ) -> bool {
        site.holds(&self.states.air_or_leaves, pos)
    }

    pub(crate) fn is_free<W: WorldGenVolume>(&self, site: &mut Site<'_, W>, pos: BlockPos) -> bool {
        self.is_valid_tree_pos(site, pos) || site.holds(&self.states.logs, pos)
    }

    pub(crate) fn is_persistent<W: WorldGenVolume>(
        &self,
        site: &mut Site<'_, W>,
        pos: BlockPos,
    ) -> bool {
        site.holds(&self.states.persistent, pos)
    }

    pub(crate) fn set_log<W: WorldGenVolume>(
        &mut self,
        site: &mut Site<'_, W>,
        pos: BlockPos,
        state: VoxelId,
    ) {
        self.buffers.logs.push(pos);
        site.set(pos, state);
    }

    pub(crate) fn set_leaf<W: WorldGenVolume>(
        &mut self,
        site: &mut Site<'_, W>,
        pos: BlockPos,
        state: VoxelId,
    ) {
        if self.buffers.leaf_set.insert(pos) {
            self.buffers.leaves.push(pos);
        }
        site.set(pos, state);
    }

    pub(crate) fn is_leaf_set(&self, pos: BlockPos) -> bool {
        self.buffers.leaf_set.contains(&pos)
    }

    pub(crate) fn place_trunk_log<W: WorldGenVolume>(
        &mut self,
        site: &mut Site<'_, W>,
        pos: BlockPos,
        axis: Option<Axis>,
    ) {
        let mut state = self.trunk_provider.state(site, pos);
        if let Some(axis) = axis {
            state = self.states.with_axis(state, axis);
        }
        self.set_log(site, pos, state);
    }

    pub(crate) fn try_place_leaf<W: WorldGenVolume>(
        &mut self,
        site: &mut Site<'_, W>,
        at: BlockPos,
    ) -> bool {
        if self.is_persistent(site, at) || !self.is_valid_tree_pos(site, at) {
            return false;
        }
        let state = self.foliage_provider.state(site, at);
        let state = self
            .states
            .with_waterlogged(state, site.holds(&site.states.water_source, at));
        self.set_leaf(site, at, state);
        true
    }

    pub(crate) fn replace_leaf_with_log<W: WorldGenVolume>(
        &mut self,
        site: &mut Site<'_, W>,
        at: BlockPos,
        axis: Axis,
    ) {
        let leaf = self.foliage_provider.state(site, at);
        if site.get(at) != leaf {
            return;
        }
        let log = self.trunk_provider.state(site, at);
        let log = self.states.with_axis(log, axis);
        self.set_leaf(site, at, log);
    }

    pub(crate) fn place_root<W: WorldGenVolume>(
        &mut self,
        site: &mut Site<'_, W>,
        provider: &StateProvider,
        pos: BlockPos,
    ) {
        let state = provider.state(site, pos);
        let wet = site.holds(&site.states.water_fluid, pos);
        let state = self.states.with_waterlogged(state, wet);
        self.buffers.roots.push(pos);
        site.set(pos, state);
    }

    pub(crate) fn place_below_trunk_block<W: WorldGenVolume>(
        &self,
        site: &mut Site<'_, W>,
        pos: BlockPos,
    ) {
        if let Some(state) = self.below_trunk_provider.optional_state(site, pos) {
            site.set(pos, state);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Limb {
    Probe,
    Place,
}

#[derive(Clone, Copy)]
struct CherryBranch<'a> {
    count: &'a IntProvider,
    start_offset_from_top: &'a UniformIntRange,
    horizontal_length: &'a IntProvider,
    end_offset_from_top: &'a IntProvider,
}

#[derive(Clone, Copy)]
struct CherrySide {
    sideways_axis: Axis,
    direction: Direction,
    offset_from_origin: i32,
    middle_continues_upwards: bool,
}

#[derive(Clone, Copy)]
struct UpwardsBranches<'a> {
    steps: &'a IntProvider,
    per_log_probability: &'a UnitFloat,
    length: &'a IntProvider,
}

#[derive(Clone, Copy)]
struct BranchStart {
    log_pos: BlockPos,
    current_height: i32,
    direction: Direction,
    offset: i32,
    steps: i32,
}

#[derive(Clone, Debug)]
pub struct Trunk {
    pub placer: TrunkPlacer,
    pub grow_through: Option<StateMask>,
}

impl Trunk {
    pub fn base(&self) -> (i32, i32, i32) {
        use TrunkPlacer::{
            Bending, Cherry, DarkOak, Fancy, Forking, Giant, MegaJungle, Poplar, Straight,
            UpwardsBranching,
        };
        match &self.placer {
            Straight {
                base_height,
                height_rand_a,
                height_rand_b,
                ..
            }
            | Forking {
                base_height,
                height_rand_a,
                height_rand_b,
            }
            | Giant {
                base_height,
                height_rand_a,
                height_rand_b,
            }
            | MegaJungle {
                base_height,
                height_rand_a,
                height_rand_b,
            }
            | DarkOak {
                base_height,
                height_rand_a,
                height_rand_b,
            }
            | Fancy {
                base_height,
                height_rand_a,
                height_rand_b,
            }
            | Bending {
                base_height,
                height_rand_a,
                height_rand_b,
                ..
            }
            | UpwardsBranching {
                base_height,
                height_rand_a,
                height_rand_b,
                ..
            }
            | Cherry {
                base_height,
                height_rand_a,
                height_rand_b,
                ..
            }
            | Poplar {
                base_height,
                height_rand_a,
                height_rand_b,
                ..
            } => (base_height.0, height_rand_a.0, height_rand_b.0),
        }
    }

    pub fn tree_height(&self, rng: &mut WorldgenRandom) -> i32 {
        let (base_height, height_rand_a, height_rand_b) = self.base();
        base_height + rng.next_i32_bound(height_rand_a + 1) + rng.next_i32_bound(height_rand_b + 1)
    }

    pub fn valid_tree_pos<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        pos: BlockPos,
    ) -> bool {
        cx.is_valid_tree_pos(site, pos)
            || self
                .grow_through
                .as_ref()
                .is_some_and(|mask| site.holds(mask, pos))
    }

    pub fn is_free<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        pos: BlockPos,
    ) -> bool {
        self.valid_tree_pos(cx, site, pos) || cx.is_free(site, pos)
    }

    fn place_log<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        pos: BlockPos,
        axis: Option<Axis>,
    ) -> bool {
        if !self.valid_tree_pos(cx, site, pos) {
            return false;
        }
        cx.place_trunk_log(site, pos, axis);
        true
    }

    fn place_log_if_free<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        pos: BlockPos,
    ) {
        if self.is_free(cx, site, pos) {
            self.place_log(cx, site, pos, None);
        }
    }

    pub fn place_trunk<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        tree_height: i32,
        origin: BlockPos,
    ) {
        match &self.placer {
            TrunkPlacer::Straight { trunk_width, .. } => {
                let width = trunk_width.0.sample(site.rng);
                let north_west = origin - IVec3::new(1, 0, 1) * ((width - 1) / 2);
                let south_east = origin + IVec3::new(1, 0, 1) * (width / 2);
                for y in 0..tree_height {
                    for z in north_west.z..=south_east.z {
                        for x in north_west.x..=south_east.x {
                            let pos = BlockPos::new(x, origin.y + y, z);
                            self.place_log(cx, site, pos, None);
                        }
                    }
                }
                cx.attach(FoliageAttachment::new(
                    north_west + IVec3::Y * tree_height,
                    0,
                    if width == 2 {
                        TrunkFootprint::Double
                    } else {
                        TrunkFootprint::Single
                    },
                ));
            }
            TrunkPlacer::Forking { .. } => self.place_forking(cx, site, tree_height, origin),
            TrunkPlacer::Giant { .. } => self.place_giant(cx, site, tree_height, origin),
            TrunkPlacer::MegaJungle { .. } => self.place_mega_jungle(cx, site, tree_height, origin),
            TrunkPlacer::DarkOak { .. } => self.place_dark_oak(cx, site, tree_height, origin),
            TrunkPlacer::Fancy { .. } => self.place_fancy(cx, site, tree_height, origin),
            TrunkPlacer::Bending {
                min_height_for_leaves,
                bend_length,
                ..
            } => self.place_bending(
                cx,
                site,
                tree_height,
                origin,
                min_height_for_leaves,
                bend_length,
            ),
            TrunkPlacer::UpwardsBranching {
                extra_branch_steps,
                place_branch_per_log_probability,
                extra_branch_length,
                ..
            } => self.place_upwards_branching(
                cx,
                site,
                tree_height,
                origin,
                UpwardsBranches {
                    steps: extra_branch_steps,
                    per_log_probability: place_branch_per_log_probability,
                    length: extra_branch_length,
                },
            ),
            TrunkPlacer::Cherry {
                branch_count,
                branch_horizontal_length,
                branch_start_offset_from_top,
                branch_end_offset_from_top,
                ..
            } => self.place_cherry(
                cx,
                site,
                tree_height,
                origin,
                CherryBranch {
                    count: branch_count,
                    start_offset_from_top: branch_start_offset_from_top,
                    horizontal_length: branch_horizontal_length,
                    end_offset_from_top: branch_end_offset_from_top,
                },
            ),
            TrunkPlacer::Poplar {
                trunk_height_above_branches,
                branch_amount,
                ..
            } => self.place_poplar(
                cx,
                site,
                tree_height,
                origin,
                trunk_height_above_branches,
                branch_amount,
            ),
        }
    }

    fn place_forking<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        tree_height: i32,
        origin: BlockPos,
    ) {
        cx.place_below_trunk_block(site, origin - IVec3::Y);
        let lean_direction = Direction::HORIZONTAL
            .get(site.rng.next_i32_bound(4) as usize)
            .copied()
            .unwrap_or(Direction::North);
        let lean_height = tree_height - site.rng.next_i32_bound(4) - 1;
        let mut lean_steps = 3 - site.rng.next_i32_bound(3);
        let (mut tx, mut tz) = (origin.x, origin.z);
        let mut end_y = None;

        for yo in 0..tree_height {
            let yy = origin.y + yo;
            if yo >= lean_height && lean_steps > 0 {
                let delta = lean_direction.normal();
                tx += delta.x;
                tz += delta.z;
                lean_steps -= 1;
            }
            if self.place_log(cx, site, BlockPos::new(tx, yy, tz), None) {
                end_y = Some(yy + 1);
            }
        }

        if let Some(y) = end_y {
            cx.attach(FoliageAttachment::new(
                BlockPos::new(tx, y, tz),
                1,
                TrunkFootprint::Single,
            ));
        }

        tx = origin.x;
        tz = origin.z;
        let branch_direction = Direction::HORIZONTAL
            .get(site.rng.next_i32_bound(4) as usize)
            .copied()
            .unwrap_or(Direction::North);
        if branch_direction != lean_direction {
            let mut yo = lean_height - site.rng.next_i32_bound(2) - 1;
            let mut branch_steps = 1 + site.rng.next_i32_bound(3);
            end_y = None;

            while yo < tree_height && branch_steps > 0 {
                if yo >= 1 {
                    let yyx = origin.y + yo;
                    let delta = branch_direction.normal();
                    tx += delta.x;
                    tz += delta.z;
                    if self.place_log(cx, site, BlockPos::new(tx, yyx, tz), None) {
                        end_y = Some(yyx + 1);
                    }
                }
                yo += 1;
                branch_steps -= 1;
            }

            if let Some(y) = end_y {
                cx.attach(FoliageAttachment::new(
                    BlockPos::new(tx, y, tz),
                    0,
                    TrunkFootprint::Single,
                ));
            }
        }
    }

    fn place_giant<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        tree_height: i32,
        origin: BlockPos,
    ) {
        let below = origin - IVec3::Y;
        cx.place_below_trunk_block(site, below);
        cx.place_below_trunk_block(site, below + IVec3::X);
        cx.place_below_trunk_block(site, below + IVec3::Z);
        cx.place_below_trunk_block(site, below + IVec3::X + IVec3::Z);

        for hh in 0..tree_height {
            self.place_log_if_free(cx, site, origin + IVec3::new(0, hh, 0));
            if hh < tree_height - 1 {
                self.place_log_if_free(cx, site, origin + IVec3::new(1, hh, 0));
                self.place_log_if_free(cx, site, origin + IVec3::new(1, hh, 1));
                self.place_log_if_free(cx, site, origin + IVec3::new(0, hh, 1));
            }
        }

        cx.attach(FoliageAttachment::new(
            origin + IVec3::Y * tree_height,
            0,
            TrunkFootprint::Double,
        ));
    }

    fn place_mega_jungle<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        tree_height: i32,
        origin: BlockPos,
    ) {
        self.place_giant(cx, site, tree_height, origin);
        let mut branch_height = tree_height - 2 - site.rng.next_i32_bound(4);

        while branch_height > tree_height / 2 {
            let angle = site.rng.next_f32() * std::f32::consts::TAU;
            let mut bx = 0;
            let mut bz = 0;

            for b in 0..5 {
                bx = (1.5 + Sine::Truncated.cos(f64::from(angle)) * b as f32) as i32;
                bz = (1.5 + Sine::Truncated.sin(f64::from(angle)) * b as f32) as i32;
                let at = origin + IVec3::new(bx, branch_height - 3 + b / 2, bz);
                self.place_log(cx, site, at, None);
            }

            cx.attach(FoliageAttachment::new(
                origin + IVec3::new(bx, branch_height, bz),
                -2,
                TrunkFootprint::Single,
            ));
            branch_height -= 2 + site.rng.next_i32_bound(4);
        }
    }

    fn place_dark_oak<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        tree_height: i32,
        origin: BlockPos,
    ) {
        let below = origin - IVec3::Y;
        cx.place_below_trunk_block(site, below);
        cx.place_below_trunk_block(site, below + IVec3::X);
        cx.place_below_trunk_block(site, below + IVec3::Z);
        cx.place_below_trunk_block(site, below + IVec3::X + IVec3::Z);

        let lean_direction = Direction::HORIZONTAL
            .get(site.rng.next_i32_bound(4) as usize)
            .copied()
            .unwrap_or(Direction::North);
        let lean_height = tree_height - site.rng.next_i32_bound(4);
        let mut lean_steps = 2 - site.rng.next_i32_bound(3);
        let (mut tx, mut tz) = (origin.x, origin.z);
        let end_y = origin.y + tree_height - 1;

        for dy in 0..tree_height {
            if dy >= lean_height && lean_steps > 0 {
                let delta = lean_direction.normal();
                tx += delta.x;
                tz += delta.z;
                lean_steps -= 1;
            }
            let at = BlockPos::new(tx, origin.y + dy, tz);
            if cx.is_air_or_leaves(site, at) {
                self.place_log(cx, site, at, None);
                self.place_log(cx, site, at + IVec3::X, None);
                self.place_log(cx, site, at + IVec3::Z, None);
                self.place_log(cx, site, at + IVec3::X + IVec3::Z, None);
            }
        }

        cx.attach(FoliageAttachment::new(
            BlockPos::new(tx, end_y, tz),
            0,
            TrunkFootprint::Double,
        ));

        for ox in -1..=2 {
            for oz in -1..=2 {
                if (!(0..=1).contains(&ox) || !(0..=1).contains(&oz))
                    && site.rng.next_i32_bound(3) <= 0
                {
                    let length = site.rng.next_i32_bound(3) + 2;
                    for branch_y in 0..length {
                        self.place_log(
                            cx,
                            site,
                            BlockPos::new(origin.x + ox, end_y - branch_y - 1, origin.z + oz),
                            None,
                        );
                    }
                    cx.attach(FoliageAttachment::new(
                        BlockPos::new(origin.x + ox, end_y, origin.z + oz),
                        0,
                        TrunkFootprint::Single,
                    ));
                }
            }
        }
    }

    fn place_fancy<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        tree_height: i32,
        origin: BlockPos,
    ) {
        let height = tree_height + 2;
        let trunk_height = (f64::from(height) * 0.618).floor() as i32;
        cx.place_below_trunk_block(site, origin - IVec3::Y);
        let clusters_per_y = 1.min((1.382 + (f64::from(height) / 13.0).powf(2.0)).floor() as i32);
        let trunk_top = origin.y + trunk_height;

        cx.attach_branch(
            FoliageAttachment::new(origin + IVec3::Y * (height - 5), 0, TrunkFootprint::Single),
            trunk_top,
        );

        for relative_y in (0..=height - 5).rev() {
            let shape = tree_shape(height, relative_y);
            if shape < 0.0 {
                continue;
            }
            for _ in 0..clusters_per_y {
                let radius = 1.0 * f64::from(shape) * (f64::from(site.rng.next_f32()) + 0.328);
                let angle = f64::from(site.rng.next_f32() * 2.0) * std::f64::consts::PI;
                let x = radius * angle.sin() + 0.5;
                let z = radius * angle.cos() + 0.5;
                let check_start =
                    origin + IVec3::new(x.floor() as i32, relative_y - 1, z.floor() as i32);
                let check_end = check_start + IVec3::Y * 5;
                if !self.make_limb(cx, site, check_start, check_end, Limb::Probe) {
                    continue;
                }
                let dx = origin.x - check_start.x;
                let dz = origin.z - check_start.z;
                let branch_height =
                    f64::from(check_start.y) - f64::from(dx * dx + dz * dz).sqrt() * 0.381;
                let branch_top = if branch_height > f64::from(trunk_top) {
                    trunk_top
                } else {
                    branch_height as i32
                };
                let check_branch_base = BlockPos::new(origin.x, branch_top, origin.z);
                if self.make_limb(cx, site, check_branch_base, check_start, Limb::Probe) {
                    cx.attach_branch(
                        FoliageAttachment::new(check_start, 0, TrunkFootprint::Single),
                        branch_top,
                    );
                }
            }
        }

        self.make_limb(
            cx,
            site,
            origin,
            origin + IVec3::Y * trunk_height,
            Limb::Place,
        );

        for index in 0..cx.attachment_count() {
            let (Some(attachment), Some(branch_base)) =
                (cx.attachment(index), cx.branch_base(index))
            else {
                continue;
            };
            let base = BlockPos::new(origin.x, branch_base, origin.z);
            if base != attachment.pos && trim_branches(height, branch_base - origin.y) {
                self.make_limb(cx, site, base, attachment.pos, Limb::Place);
            }
        }

        cx.keep_branches(|branch_base| trim_branches(height, branch_base - origin.y));
    }

    fn make_limb<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        start: BlockPos,
        end: BlockPos,
        limb: Limb,
    ) -> bool {
        if limb == Limb::Probe && start == end {
            return true;
        }
        let delta = end - start;
        let steps = delta.abs().max_element();
        let step_x = delta.x as f32 / steps as f32;
        let step_y = delta.y as f32 / steps as f32;
        let step_z = delta.z as f32 / steps as f32;

        for i in 0..=steps {
            let at = start
                + IVec3::new(
                    (0.5 + i as f32 * step_x).floor() as i32,
                    (0.5 + i as f32 * step_y).floor() as i32,
                    (0.5 + i as f32 * step_z).floor() as i32,
                );
            match limb {
                Limb::Place => {
                    self.place_log(cx, site, at, Some(log_axis(start, at)));
                }
                Limb::Probe => {
                    if !self.is_free(cx, site, at) {
                        return false;
                    }
                }
            }
        }

        true
    }

    fn place_bending<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        tree_height: i32,
        origin: BlockPos,
        min_height_for_leaves: &Bounded<1, { i32::MAX }, 1>,
        bend_length: &IntProvider,
    ) {
        let direction = Direction::HORIZONTAL
            .get(site.rng.next_i32_bound(4) as usize)
            .copied()
            .unwrap_or(Direction::North);
        let log_height = tree_height - 1;
        let mut at = origin;
        cx.place_below_trunk_block(site, at - IVec3::Y);

        for i in 0..=log_height {
            if i + 1 >= log_height + site.rng.next_i32_bound(2) {
                at += direction.normal();
            }
            if cx.is_valid_tree_pos(site, at) {
                self.place_log(cx, site, at, None);
            }
            if i >= min_height_for_leaves.0 {
                cx.attach(FoliageAttachment::new(at, 0, TrunkFootprint::Single));
            }
            at += IVec3::Y;
        }

        let dir_length = bend_length.sample(site.rng);
        for _ in 0..=dir_length {
            if cx.is_valid_tree_pos(site, at) {
                self.place_log(cx, site, at, None);
            }
            cx.attach(FoliageAttachment::new(at, 0, TrunkFootprint::Single));
            at += direction.normal();
        }
    }

    fn place_upwards_branching<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        tree_height: i32,
        origin: BlockPos,
        branches: UpwardsBranches<'_>,
    ) {
        let UpwardsBranches {
            steps: extra_branch_steps,
            per_log_probability: place_branch_per_log_probability,
            length: extra_branch_length,
        } = branches;

        for height_pos in 0..tree_height {
            let current_height = origin.y + height_pos;
            let log_pos = BlockPos::new(origin.x, current_height, origin.z);
            if self.place_log(cx, site, log_pos, None)
                && height_pos < tree_height - 1
                && site.rng.next_f32() < place_branch_per_log_probability.0 as f32
            {
                let branch_dir = Direction::HORIZONTAL
                    .get(site.rng.next_i32_bound(4) as usize)
                    .copied()
                    .unwrap_or(Direction::North);
                let branch_len = extra_branch_length.sample(site.rng);
                let branch_pos = 0.max(branch_len - extra_branch_length.sample(site.rng) - 1);
                let branch_steps = extra_branch_steps.sample(site.rng);
                let start = BranchStart {
                    log_pos,
                    current_height,
                    direction: branch_dir,
                    offset: branch_pos,
                    steps: branch_steps,
                };
                self.place_branch(cx, site, tree_height, start);
            }

            if height_pos == tree_height - 1 {
                cx.attach(FoliageAttachment::new(
                    BlockPos::new(origin.x, current_height + 1, origin.z),
                    0,
                    TrunkFootprint::Single,
                ));
            }
        }
    }

    fn place_branch<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        tree_height: i32,
        start: BranchStart,
    ) {
        let BranchStart {
            log_pos,
            current_height,
            direction: branch_dir,
            offset: branch_pos,
            steps: mut branch_steps,
        } = start;
        let mut height_along_branch = current_height + branch_pos;
        let mut log_x = log_pos.x;
        let mut log_z = log_pos.z;
        let mut index = branch_pos;

        while index < tree_height && branch_steps > 0 {
            if index >= 1 {
                let placement_height = current_height + index;
                let delta = branch_dir.normal();
                log_x += delta.x;
                log_z += delta.z;
                height_along_branch = placement_height;
                let at = BlockPos::new(log_x, placement_height, log_z);
                if self.place_log(cx, site, at, None) {
                    height_along_branch = placement_height + 1;
                }
                cx.attach(FoliageAttachment::new(at, 0, TrunkFootprint::Single));
            }
            index += 1;
            branch_steps -= 1;
        }

        if height_along_branch - current_height > 1 {
            let foliage_pos = BlockPos::new(log_x, height_along_branch, log_z);
            cx.attach(FoliageAttachment::new(
                foliage_pos,
                0,
                TrunkFootprint::Single,
            ));
            cx.attach(FoliageAttachment::new(
                foliage_pos - IVec3::Y * 2,
                0,
                TrunkFootprint::Single,
            ));
        }
    }

    fn place_cherry<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        tree_height: i32,
        origin: BlockPos,
        branch: CherryBranch<'_>,
    ) {
        let CherryBranch {
            count: branch_count,
            start_offset_from_top: branch_start_offset_from_top,
            ..
        } = branch;
        let (start_min, start_max) = (
            branch_start_offset_from_top.min_inclusive,
            branch_start_offset_from_top.max_inclusive,
        );

        cx.place_below_trunk_block(site, origin - IVec3::Y);
        let first_offset =
            0.max(tree_height - 1 + site.rng.next_int_between_inclusive(start_min, start_max));
        let mut second_offset = 0.max(
            tree_height - 1
                + site
                    .rng
                    .next_int_between_inclusive(start_min, start_max - 1),
        );
        if second_offset >= first_offset {
            second_offset += 1;
        }

        let count = branch_count.sample(site.rng);
        let has_middle_branch = count == 3;
        let has_both_side_branches = count >= 2;
        let trunk_height = if has_middle_branch {
            tree_height
        } else if has_both_side_branches {
            first_offset.max(second_offset) + 1
        } else {
            first_offset + 1
        };

        for y in 0..trunk_height {
            self.place_log(cx, site, origin + IVec3::Y * y, None);
        }

        if has_middle_branch {
            cx.attach(FoliageAttachment::new(
                origin + IVec3::Y * trunk_height,
                0,
                TrunkFootprint::Single,
            ));
        }

        let tree_direction = Direction::HORIZONTAL
            .get(site.rng.next_i32_bound(4) as usize)
            .copied()
            .unwrap_or(Direction::North);
        let sideways = tree_direction.axis();
        let first = CherrySide {
            sideways_axis: sideways,
            direction: tree_direction,
            offset_from_origin: first_offset,
            middle_continues_upwards: first_offset < trunk_height - 1,
        };
        let first = self.generate_branch(cx, site, tree_height, origin, branch, first);
        cx.attach(first);
        if has_both_side_branches {
            let second = CherrySide {
                sideways_axis: sideways,
                direction: tree_direction.opposite(),
                offset_from_origin: second_offset,
                middle_continues_upwards: second_offset < trunk_height - 1,
            };
            let second = self.generate_branch(cx, site, tree_height, origin, branch, second);
            cx.attach(second);
        }
    }

    fn generate_branch<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        tree_height: i32,
        origin: BlockPos,
        branch: CherryBranch<'_>,
        side: CherrySide,
    ) -> FoliageAttachment {
        let CherryBranch {
            horizontal_length: branch_horizontal_length,
            end_offset_from_top: branch_end_offset_from_top,
            ..
        } = branch;
        let CherrySide {
            sideways_axis,
            direction: branch_direction,
            offset_from_origin,
            middle_continues_upwards,
        } = side;

        let mut log_pos = origin + IVec3::Y * offset_from_origin;
        let branch_end_offset = tree_height - 1 + branch_end_offset_from_top.sample(site.rng);
        let extend = middle_continues_upwards || branch_end_offset < offset_from_origin;
        let distance_to_trunk = branch_horizontal_length.sample(site.rng) + i32::from(extend);
        let branch_end_pos =
            origin + branch_direction.normal() * distance_to_trunk + IVec3::Y * branch_end_offset;
        let steps_horizontally = if extend { 2 } else { 1 };

        for _ in 0..steps_horizontally {
            log_pos += branch_direction.normal();
            self.place_log(cx, site, log_pos, Some(sideways_axis));
        }

        let vertical_direction = if branch_end_pos.y > log_pos.y {
            Direction::Up
        } else {
            Direction::Down
        };

        loop {
            let distance = (*log_pos - *branch_end_pos).abs().element_sum();
            if distance == 0 {
                return FoliageAttachment::new(
                    branch_end_pos + IVec3::Y,
                    0,
                    TrunkFootprint::Single,
                );
            }
            let chance = (branch_end_pos.y - log_pos.y).abs() as f32 / distance as f32;
            let grow_vertically = site.rng.next_f32() < chance;
            log_pos += if grow_vertically {
                vertical_direction
            } else {
                branch_direction
            }
            .normal();
            let axis = if grow_vertically {
                None
            } else {
                Some(sideways_axis)
            };
            self.place_log(cx, site, log_pos, axis);
        }
    }

    fn place_poplar<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        tree_height: i32,
        origin: BlockPos,
        trunk_height_above_branches: &IntProvider,
        branch_amount: &IntProvider,
    ) {
        cx.place_below_trunk_block(site, origin - IVec3::Y);
        let trunk_height_up_to_branches =
            tree_height - trunk_height_above_branches.sample(site.rng);

        for y in 0..tree_height {
            self.place_log(cx, site, origin + IVec3::Y * y, None);
            let directions = shuffled_branch_directions(site.rng);
            if trunk_height_up_to_branches - 1 == y {
                let branches = branch_amount.sample(site.rng);
                for branch_direction in directions.take(branches.max(0) as usize) {
                    self.place_log(
                        cx,
                        site,
                        origin + IVec3::Y * y + branch_direction.normal(),
                        Some(branch_direction.axis()),
                    );
                }
            }
        }

        cx.attach(FoliageAttachment::new(
            origin + IVec3::Y * trunk_height_up_to_branches,
            0,
            TrunkFootprint::Single,
        ));
    }
}

fn shuffled_branch_directions(rng: &mut WorldgenRandom) -> impl Iterator<Item = Direction> + use<> {
    all_shuffled(rng)
        .into_iter()
        .filter(|direction| !direction.is_vertical())
}

fn trim_branches(height: i32, local_y: i32) -> bool {
    f64::from(local_y) >= f64::from(height) * 0.2
}

fn tree_shape(height: i32, y: i32) -> f32 {
    if (y as f32) < height as f32 * 0.3 {
        return -1.0;
    }
    let radius = height as f32 / 2.0;
    let adjacent = radius - y as f32;
    let mut distance = (radius * radius - adjacent * adjacent).sqrt();
    if adjacent == 0.0 {
        distance = radius;
    } else if adjacent.abs() >= radius {
        return 0.0;
    }
    distance * 0.5
}

fn log_axis(start: BlockPos, at: BlockPos) -> Axis {
    let x_diff = (at.x - start.x).abs();
    let z_diff = (at.z - start.z).abs();
    let max_diff = x_diff.max(z_diff);
    if max_diff == 0 {
        Axis::Y
    } else if x_diff == max_diff {
        Axis::X
    } else {
        Axis::Z
    }
}

#[cfg(test)]
pub(crate) mod harness {
    use rustc_hash::FxHashMap as HashMap;
    use std::sync::Arc;

    use fixedbitset::FixedBitSet;
    use mcrs_minecraft_chunk::VoxelId;
    use mcrs_minecraft_random::Random;
    use mcrs_minecraft_random::worldgen::WorldgenRandom;
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, Site, StateMask};

    use super::{TreeBuffers, TreeContext, TreeStates};
    use crate::provider::StateProvider;
    use mcrs_minecraft_worldgen_feature::placer::BoxRegion;
    use mcrs_voxel::BlockPos;

    pub const AIR: VoxelId = VoxelId(0);
    pub const LOG: VoxelId = VoxelId(1);
    pub const LOG_X: VoxelId = VoxelId(2);
    pub const LOG_Y: VoxelId = VoxelId(3);
    pub const LOG_Z: VoxelId = VoxelId(4);
    pub const LEAF: VoxelId = VoxelId(5);
    pub const DIRT: VoxelId = VoxelId(6);

    pub fn mask(ids: &[VoxelId]) -> StateMask {
        let mut bits = FixedBitSet::with_capacity(16);
        for id in ids {
            bits.insert(id.0 as usize);
        }
        Arc::new(bits)
    }

    pub fn uniform(min: i32, max: i32) -> String {
        format!(r#"{{"type":"minecraft:uniform","min_inclusive":{min},"max_inclusive":{max}}}"#)
    }

    pub fn states() -> TreeStates {
        TreeStates {
            valid_tree_pos: mask(&[AIR]),
            logs: mask(&[LOG, LOG_X, LOG_Y, LOG_Z]),
            air_or_leaves: mask(&[AIR, LEAF]),
            persistent: mask(&[]),
            axis: HashMap::from_iter([(LOG.0, [LOG_X, LOG_Y, LOG_Z])]),
            waterlogged: HashMap::default(),
        }
    }

    #[derive(Debug, PartialEq, Eq)]
    pub struct Pin {
        pub writes: usize,
        pub digest: u64,
        pub rng_after: [i64; 2],
    }

    fn digest(writes: &[(BlockPos, VoxelId)]) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for (pos, state) in writes {
            for byte in pos
                .x
                .to_le_bytes()
                .iter()
                .chain(&pos.y.to_le_bytes())
                .chain(&pos.z.to_le_bytes())
                .chain(&state.0.to_le_bytes())
            {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        hash
    }

    pub fn run<F>(seed: u64, body: F) -> Pin
    where
        F: FnOnce(&mut TreeContext<'_>, &mut Site<'_, BoxRegion>),
    {
        let states = states();
        let trunk = StateProvider::Simple(LOG);
        let foliage = StateProvider::Simple(LEAF);
        let below = StateProvider::Simple(DIRT);
        let mut volume = BoxRegion::arena();
        let mut rng = WorldgenRandom::new(seed);
        let writes = {
            let world = volume.world.clone();
            let mut denied = DeniedAccesses::default();
            let mut site = Site {
                volume: &mut volume,
                states: &world,
                denied: &mut denied,
                rng: &mut rng,
            };
            let mut buffers = TreeBuffers::default();
            let mut cx = TreeContext::new(&states, &trunk, &foliage, &below, &mut buffers);
            body(&mut cx, &mut site);
            site.volume.writes.clone()
        };
        Pin {
            writes: writes.len(),
            digest: digest(&writes),
            rng_after: [rng.next_i64(), rng.next_i64()],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::harness::*;
    use super::*;
    use mcrs_minecraft_random::worldgen::WorldgenRandom;
    use mcrs_minecraft_worldgen_feature::placer::DeniedAccesses;

    fn placer(kind: &str, rest: &str) -> Trunk {
        placer_through(kind, rest, mask(&[]))
    }

    fn placer_through(kind: &str, rest: &str, grow_through: StateMask) -> Trunk {
        let json = format!(r#"{{"type":"minecraft:{kind}_trunk_placer",{rest}}}"#);
        Trunk {
            placer: serde_json::from_str(&json).unwrap(),
            grow_through: Some(grow_through),
        }
    }

    fn base(base_height: i32, height_rand_a: i32, height_rand_b: i32) -> String {
        format!(
            r#""base_height":{base_height},"height_rand_a":{height_rand_a},"height_rand_b":{height_rand_b}"#
        )
    }

    pub(crate) fn cases() -> Vec<(&'static str, Trunk)> {
        vec![
            ("straight", placer("straight", &base(4, 2, 0))),
            ("forking", placer("forking", &base(5, 2, 1))),
            ("giant", placer("giant", &base(10, 2, 15))),
            ("mega_jungle", placer("mega_jungle", &base(10, 2, 15))),
            ("dark_oak", placer("dark_oak", &base(6, 2, 1))),
            ("fancy", placer("fancy", &base(3, 11, 0))),
            (
                "bending",
                placer(
                    "bending",
                    &format!(
                        r#"{},"min_height_for_leaves":4,"bend_length":{}"#,
                        base(5, 2, 1),
                        uniform(1, 4)
                    ),
                ),
            ),
            (
                "upwards_branching",
                placer_through(
                    "upwards_branching",
                    &format!(
                        r#"{},"extra_branch_steps":{},"place_branch_per_log_probability":0.5,"extra_branch_length":{},"can_grow_through":[]"#,
                        base(4, 5, 2),
                        uniform(2, 3),
                        uniform(2, 5)
                    ),
                    mask(&[DIRT]),
                ),
            ),
            (
                "cherry",
                placer(
                    "cherry",
                    &format!(
                        r#"{},"branch_count":{},"branch_horizontal_length":{},"branch_start_offset_from_top":{{"min_inclusive":-4,"max_inclusive":-3}},"branch_end_offset_from_top":{}"#,
                        base(7, 1, 0),
                        uniform(1, 3),
                        uniform(2, 4),
                        uniform(-4, -2)
                    ),
                ),
            ),
            (
                "poplar",
                placer(
                    "poplar",
                    &format!(
                        r#"{},"trunk_height_above_branches":{},"branch_amount":{}"#,
                        base(9, 3, 0),
                        uniform(1, 3),
                        uniform(1, 4)
                    ),
                ),
            ),
        ]
    }

    fn pin_of(placer: &Trunk) -> Pin {
        run(42, |cx, site| {
            let tree_height = placer.tree_height(site.rng);
            placer.place_trunk(cx, site, tree_height, BlockPos::new(8, 64, 8));
        })
    }

    #[test]
    fn a_wide_straight_trunk_fills_a_square_hung_from_its_north_west_corner() {
        let origin = BlockPos::new(8, 64, 8);
        for (width, corner, trunk_width) in [
            (2, origin, TrunkFootprint::Double),
            (3, origin - IVec3::new(1, 0, 1), TrunkFootprint::Single),
        ] {
            let trunk = placer(
                "straight",
                &format!(r#"{},"trunk_width":{width}"#, base(4, 0, 0)),
            );
            let mut attachments = Vec::new();
            let pin = run(42, |cx, site| {
                trunk.place_trunk(cx, site, 4, origin);
                attachments.clone_from(&cx.buffers.attachments);
            });
            assert_eq!(pin.writes, (width * width * 4) as usize, "width {width}");
            assert_eq!(
                attachments,
                vec![FoliageAttachment::new(
                    corner + IVec3::Y * 4,
                    0,
                    trunk_width
                )],
                "width {width}"
            );
        }
    }

    #[test]
    fn every_trunk_placer_writes_and_draws_what_it_did() {
        let expected = TRUNK_PINS;
        assert_eq!(
            cases().len(),
            expected.len(),
            "a trunk placer has no pin row, and zip would skip it"
        );
        for ((name, placer), (pin_name, writes, digest, lo, hi)) in cases().iter().zip(expected) {
            assert_eq!(name, pin_name);
            assert_eq!(
                pin_of(placer),
                Pin {
                    writes: *writes,
                    digest: *digest,
                    rng_after: [*lo, *hi],
                },
                "{name}"
            );
        }
    }

    #[test]
    fn all_shuffled_spends_five_draws_over_six_faces() {
        let mut rng = WorldgenRandom::new(7);
        let shuffled = all_shuffled(&mut rng);

        let mut replay = WorldgenRandom::new(7);
        for size in (2..=6).rev() {
            replay.next_i32_bound(size);
        }
        assert_eq!(rng.next_i64(), replay.next_i64());

        let mut sorted = shuffled;
        sorted.sort_by_key(|direction| *direction as u8);
        assert_eq!(sorted, Direction::ALL);
    }

    #[test]
    fn poplar_branch_directions_burn_the_vertical_draws() {
        let mut rng = WorldgenRandom::new(3);
        let directions = shuffled_branch_directions(&mut rng);
        assert_eq!(directions.count(), 4);

        let mut replay = WorldgenRandom::new(3);
        assert_eq!(all_shuffled(&mut replay).len(), 6);
        assert_eq!(rng.next_i64(), replay.next_i64());
    }

    #[test]
    fn upwards_branching_grows_through_its_own_set() {
        let states = states();
        let trunk = StateProvider::Simple(LOG);
        let mut volume =
            mcrs_minecraft_worldgen_feature::placer::BoxRegion::arena_with([((0, 0, 0), DIRT)]);
        let world = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut rng = WorldgenRandom::new(0);
        let mut site = Site {
            volume: &mut volume,
            states: &world,
            denied: &mut denied,
            rng: &mut rng,
        };
        let mut buffers = TreeBuffers::default();
        let mut cx = TreeContext::new(&states, &trunk, &trunk, &trunk, &mut buffers);

        let branching = format!(
            r#"{},"extra_branch_steps":1,"place_branch_per_log_probability":0.5,"extra_branch_length":1,"can_grow_through":[]"#,
            base(4, 0, 0)
        );
        let widened = placer_through("upwards_branching", &branching, mask(&[DIRT]));
        let plain = placer("upwards_branching", &branching);
        let at = BlockPos::new(0, 0, 0);

        assert!(widened.valid_tree_pos(&mut cx, &mut site, at));
        assert!(!plain.valid_tree_pos(&mut cx, &mut site, at));
        assert!(!cx.is_free(&mut site, at));
        assert!(widened.is_free(&mut cx, &mut site, at));
    }

    const TRUNK_PINS: &[(&str, usize, u64, i64, i64)] = &[
        (
            "straight",
            4,
            0x2642b079ecac3c45,
            -7542733517267348717,
            8419651034261488620,
        ),
        (
            "forking",
            6,
            0x1e7ceb74913b9542,
            8279452172130654682,
            -9216016237315099191,
        ),
        (
            "giant",
            65,
            0xce21451beb34137b,
            -7542733517267348717,
            8419651034261488620,
        ),
        (
            "mega_jungle",
            70,
            0x36cf09bfda91835f,
            6246239634428928527,
            -8459460179258084900,
        ),
        (
            "dark_oak",
            50,
            0xd87e273705310f97,
            2822226322599572119,
            6941004565637124823,
        ),
        (
            "fancy",
            13,
            0xa712ddd318dc8ba1,
            -9216016237315099191,
            9206045780119831739,
        ),
        (
            "bending",
            10,
            0x5a03249eed705aa2,
            -8459460179258084900,
            9081162006476405355,
        ),
        (
            "upwards_branching",
            5,
            0x2641e17d6b37e5a7,
            -8459460179258084900,
            9081162006476405355,
        ),
        (
            "cherry",
            14,
            0xc0dac50b7b53c888,
            6291911111200600484,
            745457548877867930,
        ),
        (
            "poplar",
            13,
            0xf3a2ac606b2964ad,
            -7510485065780809262,
            -8755759951304656740,
        ),
    ];
}
