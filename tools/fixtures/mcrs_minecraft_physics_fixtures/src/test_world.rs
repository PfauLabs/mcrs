use glam::DVec3;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;
use mcrs_voxel::LocalPos;
use mcrs_voxel::SectionPos;
use rustc_hash::FxHashMap;
use rustc_hash::FxHashSet;

use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_shape::BlockFlags;
use mcrs_minecraft_collision_shape::BlockMotion;
use mcrs_minecraft_collision_shape::BubbleColumnKind;
use mcrs_minecraft_collision_shape::CollisionTable;
use mcrs_minecraft_collision_shape::CollisionTableBuilder;
use mcrs_minecraft_collision_shape::ContextShape;
use mcrs_minecraft_collision_shape::FluidKind;
use mcrs_minecraft_collision_shape::InsideBoxes;
use mcrs_minecraft_collision_shape::InsideEffect;
use mcrs_minecraft_collision_shape::PathType;
use mcrs_minecraft_collision_shape::StateFluid;
use mcrs_minecraft_collision_shape::StateSpec;
use mcrs_minecraft_collision_world::CollisionSection;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::SectionLookup;
use mcrs_minecraft_collision_world::SectionMasks;
use mcrs_minecraft_collision_world::WorldBorder;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TestWorld {
    blocks: FxHashMap<BlockPos, BlockStateId>,
    unloaded: FxHashSet<(i32, i32)>,
    masks: FxHashMap<SectionPos, SectionMasks>,
    border: Option<WorldBorder>,
    min_y: i32,
    max_y: i32,
}

impl TestWorld {
    #[must_use]
    pub fn new() -> Self {
        Self {
            min_y: -64,
            max_y: 319,
            ..Self::default()
        }
    }

    pub fn set(&mut self, at: BlockPos, state: BlockStateId) {
        if state == BlockStateId::AIR {
            self.blocks.remove(&at);
        } else {
            self.blocks.insert(at, state);
        }
        self.masks.clear();
    }

    pub fn fill(&mut self, min: BlockPos, max: BlockPos, state: BlockStateId) {
        for z in min.z..=max.z {
            for y in min.y..=max.y {
                for x in min.x..=max.x {
                    self.set(BlockPos::new(x, y, z), state);
                }
            }
        }
    }

    #[must_use]
    pub fn get(&self, at: BlockPos) -> BlockStateId {
        self.blocks.get(&at).copied().unwrap_or(BlockStateId::AIR)
    }

    pub fn unload_chunk(&mut self, chunk_x: i32, chunk_z: i32) {
        self.unloaded.insert((chunk_x, chunk_z));
    }

    pub fn set_border(&mut self, border: Option<WorldBorder>) {
        self.border = border;
    }

    pub fn build_masks(&mut self, table: &CollisionTable) {
        let sections: FxHashSet<SectionPos> =
            self.blocks.keys().map(|&at| SectionPos::from(at)).collect();
        let mut masks = FxHashMap::default();
        for section in sections {
            let origin = section.min_block();
            let built = SectionMasks::from_states(table, |local| {
                self.get(BlockPos::new(
                    origin.x + i32::from(local.x()),
                    origin.y + i32::from(local.y()),
                    origin.z + i32::from(local.z()),
                ))
            });
            masks.insert(section, built);
        }
        self.masks = masks;
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TestSection<'a> {
    world: &'a TestWorld,
    origin: BlockPos,
    masks: Option<&'a SectionMasks>,
}

impl CollisionSection for TestSection<'_> {
    fn masks(&self) -> Option<&SectionMasks> {
        self.masks
    }

    fn state(&self, at: LocalPos) -> BlockStateId {
        self.world.get(BlockPos::new(
            self.origin.x + i32::from(at.x()),
            self.origin.y + i32::from(at.y()),
            self.origin.z + i32::from(at.z()),
        ))
    }
}

impl CollisionWorld for TestWorld {
    type Section<'a> = TestSection<'a>;

    fn section(&self, at: SectionPos) -> SectionLookup<TestSection<'_>> {
        let origin = at.min_block();
        if origin.y + 15 < self.min_y || origin.y > self.max_y {
            return SectionLookup::Outside;
        }
        if self.unloaded.contains(&(at.x, at.z)) {
            return SectionLookup::Unloaded;
        }
        SectionLookup::Loaded(TestSection {
            world: self,
            origin,
            masks: if self.masks.is_empty() {
                None
            } else {
                Some(self.masks.get(&at).unwrap_or(&SectionMasks::EMPTY))
            },
        })
    }

    fn border(&self) -> Option<&WorldBorder> {
        self.border.as_ref()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TestBlocks {
    pub table: CollisionTable,
    pub stone: BlockStateId,
    pub bottom_slab: BlockStateId,
    pub top_slab: BlockStateId,
    pub carpet: BlockStateId,
    pub fence: BlockStateId,
    pub wall: BlockStateId,
    pub stairs: BlockStateId,
    pub snow: [BlockStateId; 8],
    pub off_grid: BlockStateId,
    pub ice: BlockStateId,
    pub slime: BlockStateId,
    pub soul_sand: BlockStateId,
    pub honey: BlockStateId,
    pub bed: BlockStateId,
    pub cobweb: BlockStateId,
    pub sweet_berry_bush: BlockStateId,
    pub tripwire: BlockStateId,
    pub scaffolding: BlockStateId,
    pub powder_snow: BlockStateId,
    pub water: BlockStateId,
    pub flowing_water: [BlockStateId; 7],
    pub falling_water: BlockStateId,
    pub lava: BlockStateId,
    pub flowing_lava: [BlockStateId; 7],
    pub waterlogged_bottom_slab: BlockStateId,
    pub waterlogged_stairs: BlockStateId,
    pub bubble_column_up: BlockStateId,
    pub bubble_column_down: BlockStateId,
}

const PIXEL: f64 = 1.0 / 16.0;

fn cube(min: [f64; 3], max: [f64; 3]) -> Aabb {
    Aabb::new(DVec3::from_array(min), DVec3::from_array(max))
}

impl TestBlocks {
    #[must_use]
    #[expect(clippy::too_many_lines, reason = "one flat list of the test states")]
    pub fn new() -> Self {
        let mut builder = CollisionTableBuilder::new();
        let mut push = |boxes: &[Aabb], flags: BlockFlags, motion: BlockMotion| {
            let path = if flags.intersects(BlockFlags::FENCE | BlockFlags::WALL) {
                PathType::Fence
            } else if boxes.is_empty() {
                PathType::Open
            } else {
                PathType::Blocked
            };
            builder
                .push(StateSpec {
                    boxes,
                    context: None,
                    flags,
                    inside: InsideEffect::None,
                    inside_shape: InsideBoxes::FullCube,
                    motion,
                    path,
                    fluid: StateFluid::EMPTY,
                })
                .unwrap_or(BlockStateId::AIR)
        };
        let plain = BlockFlags::empty();
        let default = BlockMotion::DEFAULT;
        let _air = push(&[], plain, default);
        let stone = push(
            &[cube([0.0; 3], [1.0; 3])],
            BlockFlags::SUFFOCATES | BlockFlags::SOLID_RENDER | BlockFlags::LEGACY_SOLID,
            default,
        );
        let bottom_slab = push(&[cube([0.0; 3], [1.0, 0.5, 1.0])], plain, default);
        let top_slab = push(&[cube([0.0, 0.5, 0.0], [1.0; 3])], plain, default);
        let carpet = push(&[cube([0.0; 3], [1.0, PIXEL, 1.0])], plain, default);
        let fence = push(
            &[cube(
                [6.0 * PIXEL, 0.0, 6.0 * PIXEL],
                [10.0 * PIXEL, 1.5, 10.0 * PIXEL],
            )],
            BlockFlags::FENCE,
            default,
        );
        let wall = push(
            &[cube(
                [4.0 * PIXEL, 0.0, 4.0 * PIXEL],
                [12.0 * PIXEL, 1.5, 12.0 * PIXEL],
            )],
            BlockFlags::WALL,
            default,
        );
        let stairs = push(
            &[
                cube([0.0; 3], [1.0, 0.5, 1.0]),
                cube([0.0, 0.5, 0.5], [1.0; 3]),
            ],
            plain,
            default,
        );
        let snow = core::array::from_fn(|index| {
            let height = (index as f64 + 1.0) * 2.0 * PIXEL;
            push(&[cube([0.0; 3], [1.0, height, 1.0])], plain, default)
        });
        let off_grid = push(
            &[cube([0.3; 3], [0.7, 0.45, 0.7])],
            BlockFlags::OFF_GRID,
            default,
        );
        let ice = push(
            &[cube([0.0; 3], [1.0; 3])],
            plain,
            BlockMotion {
                friction: 0.98,
                ..default
            },
        );
        let slime = push(
            &[cube([0.0; 3], [1.0; 3])],
            BlockFlags::SLIME | BlockFlags::STEP_ACTION,
            BlockMotion {
                friction: 0.8,
                bounce: 1.0,
                ..default
            },
        );
        let soul_sand = push(
            &[cube([0.0; 3], [1.0, 14.0 * PIXEL, 1.0])],
            plain,
            BlockMotion {
                speed_factor: 0.4,
                ..default
            },
        );
        let honey = push(
            &[cube(
                [PIXEL, 0.0, PIXEL],
                [15.0 * PIXEL, 15.0 * PIXEL, 15.0 * PIXEL],
            )],
            BlockFlags::SUPPRESSES_BOUNCE,
            BlockMotion {
                speed_factor: 0.4,
                jump_factor: 0.5,
                ..default
            },
        );
        let bed = push(
            &[cube([0.0; 3], [1.0, 9.0 * PIXEL, 1.0])],
            plain,
            BlockMotion {
                bounce: 0.75,
                ..default
            },
        );
        let mut push_special = |context: Option<ContextShape>,
                                flags: BlockFlags,
                                inside: InsideEffect,
                                fluid: StateFluid| {
            builder
                .push(StateSpec {
                    boxes: &[],
                    context,
                    flags,
                    inside,
                    inside_shape: match context {
                        Some(ContextShape::PowderSnow) => InsideBoxes::Collision,
                        _ => InsideBoxes::FullCube,
                    },
                    motion: default,
                    path: match context {
                        Some(ContextShape::Scaffolding { .. }) => PathType::Blocked,
                        _ if flags.contains(BlockFlags::FLUID) => PathType::Water,
                        _ => PathType::Open,
                    },
                    fluid,
                })
                .unwrap_or(BlockStateId::AIR)
        };
        let cobweb = push_special(
            None,
            BlockFlags::INSIDE_ACTION | BlockFlags::FALL_DAMAGE_RESETTING,
            InsideEffect::Cobweb,
            StateFluid::EMPTY,
        );
        let sweet_berry_bush = push_special(
            None,
            BlockFlags::INSIDE_ACTION | BlockFlags::FALL_DAMAGE_RESETTING,
            InsideEffect::SweetBerryBush,
            StateFluid::EMPTY,
        );
        let scaffolding = push_special(
            Some(ContextShape::Scaffolding { bottom: false }),
            BlockFlags::CLIMBABLE,
            InsideEffect::None,
            StateFluid::EMPTY,
        );
        let powder_snow = push_special(
            Some(ContextShape::PowderSnow),
            BlockFlags::INSIDE_ACTION,
            InsideEffect::PowderSnow,
            StateFluid::EMPTY,
        );
        let water_flags = BlockFlags::FLUID
            | BlockFlags::WATER
            | BlockFlags::OWN_SPEED_FACTOR
            | BlockFlags::COARSE_NEAR;
        let water = push_special(
            None,
            water_flags,
            InsideEffect::None,
            StateFluid::new(FluidKind::Water, 8, true, None),
        );
        let flowing_water = core::array::from_fn(|index| {
            push_special(
                None,
                water_flags,
                InsideEffect::None,
                StateFluid::new(FluidKind::Water, (index as u8) + 1, false, None),
            )
        });
        let falling_water = push_special(
            None,
            water_flags,
            InsideEffect::None,
            StateFluid::new(FluidKind::Water, 8, false, None),
        );
        let lava_flags = BlockFlags::FLUID | BlockFlags::LIQUID_BLOCK | BlockFlags::COARSE_NEAR;
        let lava = push_special(
            None,
            lava_flags,
            InsideEffect::None,
            StateFluid::new(FluidKind::Lava, 8, true, None),
        );
        let flowing_lava = core::array::from_fn(|index| {
            push_special(
                None,
                lava_flags,
                InsideEffect::None,
                StateFluid::new(FluidKind::Lava, (index as u8) + 1, false, None),
            )
        });
        let bubble_flags =
            water_flags | BlockFlags::COARSE_BUBBLE_COLUMN | BlockFlags::INSIDE_ACTION;
        let bubble_column_up = push_special(
            None,
            bubble_flags,
            InsideEffect::None,
            StateFluid::new(FluidKind::Water, 8, true, Some(BubbleColumnKind::Up)),
        );
        let bubble_column_down = push_special(
            None,
            bubble_flags,
            InsideEffect::None,
            StateFluid::new(FluidKind::Water, 8, true, Some(BubbleColumnKind::DragDown)),
        );
        let tripwire = builder
            .push(StateSpec {
                boxes: &[],
                context: None,
                flags: BlockFlags::INSIDE_ACTION,
                inside: InsideEffect::None,
                inside_shape: InsideBoxes::Boxes(&[cube(
                    [0.0, PIXEL, 0.0],
                    [1.0, 2.5 * PIXEL, 1.0],
                )]),
                motion: default,
                path: PathType::Open,
                fluid: StateFluid::EMPTY,
            })
            .unwrap_or(BlockStateId::AIR);
        let waterlogged_bottom_slab = builder
            .push(StateSpec {
                boxes: &[cube([0.0; 3], [1.0, 0.5, 1.0])],
                context: None,
                flags: BlockFlags::FLUID | BlockFlags::WATER | BlockFlags::COARSE_NEAR,
                inside: InsideEffect::None,
                inside_shape: InsideBoxes::FullCube,
                motion: default,
                path: PathType::Water,
                fluid: StateFluid::new(FluidKind::Water, 8, true, None),
            })
            .unwrap_or(BlockStateId::AIR);
        let waterlogged_stairs = builder
            .push(StateSpec {
                boxes: &[
                    cube([0.0; 3], [1.0, 0.5, 1.0]),
                    cube([0.0, 0.5, 0.5], [1.0; 3]),
                ],
                context: None,
                flags: BlockFlags::FLUID | BlockFlags::WATER | BlockFlags::COARSE_NEAR,
                inside: InsideEffect::None,
                inside_shape: InsideBoxes::FullCube,
                motion: default,
                path: PathType::Water,
                fluid: StateFluid::new(FluidKind::Water, 8, true, None),
            })
            .unwrap_or(BlockStateId::AIR);
        Self {
            table: builder.build(),
            stone,
            bottom_slab,
            top_slab,
            carpet,
            fence,
            wall,
            stairs,
            snow,
            off_grid,
            ice,
            slime,
            soul_sand,
            honey,
            bed,
            cobweb,
            sweet_berry_bush,
            tripwire,
            scaffolding,
            powder_snow,
            water,
            flowing_water,
            falling_water,
            lava,
            flowing_lava,
            waterlogged_bottom_slab,
            waterlogged_stairs,
            bubble_column_up,
            bubble_column_down,
        }
    }

    #[must_use]
    pub fn solid_states(&self) -> Vec<BlockStateId> {
        let mut states = vec![
            self.stone,
            self.bottom_slab,
            self.top_slab,
            self.carpet,
            self.fence,
            self.wall,
            self.stairs,
            self.off_grid,
            self.ice,
            self.slime,
            self.soul_sand,
            self.honey,
            self.bed,
        ];
        states.extend(self.snow);
        states
    }
}

impl Default for TestBlocks {
    fn default() -> Self {
        Self::new()
    }
}
