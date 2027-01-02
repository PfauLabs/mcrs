use glam::IVec3;
use mcrs_minecraft_block::StateMask;
use mcrs_minecraft_block_entity::{ContainerData, TypedBlockEntity};
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_resource::ResourceKey;
use mcrs_minecraft_worldgen_feature::compile::{BlockResolver, FeatureCompileError};
use mcrs_minecraft_worldgen_feature::placer::{Site, WorldGenVolume, WorldStates};
use mcrs_minecraft_worldgen_structure::PieceBox;
use mcrs_minecraft_worldgen_structure::orient::{Orientation, Oriented, world_pos};
use mcrs_minecraft_worldgen_template_place::{
    GeneratedEntity, PieceTarget, block_mask, reorient, state,
};
use mcrs_voxel::{BlockPos, BoundingBox};

use mcrs_minecraft_block_key::block_keys::Block;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AirPolicy {
    Place,
    Skip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Containment {
    Free,
    Inside,
}

#[derive(Clone, Debug)]
pub struct ChestStates {
    pub facing: [VoxelId; 4],
    pub states: StateMask,
}

impl ChestStates {
    pub(crate) fn facing(&self, facing: Direction) -> Option<VoxelId> {
        let [north, east, south, west] = self.facing;
        match facing {
            Direction::North => Some(north),
            Direction::East => Some(east),
            Direction::South => Some(south),
            Direction::West => Some(west),
            Direction::Up | Direction::Down => None,
        }
    }

    pub(crate) fn compile(blocks: &impl BlockResolver) -> Result<Self, FeatureCompileError> {
        let facing = |name| state(blocks, Block::Chest, &[("facing", name)]);
        Ok(ChestStates {
            facing: [
                facing("north")?,
                facing("east")?,
                facing("south")?,
                facing("west")?,
            ],
            states: block_mask(blocks, &[Block::Chest])?,
        })
    }
}

pub(crate) fn replaceable_by_structures(
    blocks: &impl BlockResolver,
    world: &WorldStates,
) -> Result<StateMask, FeatureCompileError> {
    let plants = block_mask(
        blocks,
        &[Block::GlowLichen, Block::Seagrass, Block::TallSeagrass],
    )?;
    Ok(StateMask::union([
        &world.air_states,
        &world.water_states,
        &world.lava_states,
        &plants,
    ]))
}

pub struct PieceCanvas<'a, W: WorldGenVolume, R = WorldgenRandom> {
    pub site: Site<'a, W, R>,
    pub spawns: &'a mut Vec<GeneratedEntity>,
    pub bounds: PieceBox,
    pub orientation: Option<Orientation>,
    pub clip: BoundingBox,
    pub keep: Option<&'a StateMask>,
}

impl<'a, W: WorldGenVolume> PieceCanvas<'a, W> {
    pub fn over(
        target: &'a mut PieceTarget<'_, W>,
        bounds: PieceBox,
        orientation: Option<Orientation>,
    ) -> Self {
        PieceCanvas {
            site: target.site.reborrow(),
            spawns: target.spawns,
            bounds,
            orientation,
            clip: target.clip,
            keep: None,
        }
    }
}

impl<W: WorldGenVolume, R: Random> PieceCanvas<'_, W, R> {
    pub(crate) fn world_pos(&self, x: i32, y: i32, z: i32) -> BlockPos {
        world_pos(self.orientation, self.bounds, IVec3::new(x, y, z))
    }

    fn oriented(&self, state: &Oriented) -> VoxelId {
        state.get(self.orientation.unwrap_or(Orientation::North))
    }

    pub(crate) fn place(&mut self, state: &Oriented, x: i32, y: i32, z: i32) {
        let pos = self.world_pos(x, y, z);
        if self.clip.is_inside(pos) && !self.keep.is_some_and(|keep| self.site.holds(keep, pos)) {
            let state = self.oriented(state);
            self.site.set(pos, state);
        }
    }

    pub(crate) fn get(&mut self, x: i32, y: i32, z: i32) -> VoxelId {
        let pos = self.world_pos(x, y, z);
        if self.clip.is_inside(pos) {
            self.site.get(pos)
        } else {
            self.site.states.air
        }
    }

    pub(crate) fn is_air(&mut self, x: i32, y: i32, z: i32) -> bool {
        let state = self.get(x, y, z);
        self.site.states.air_states.contains(state.0 as usize)
    }

    pub(crate) fn generate_box(
        &mut self,
        min: [i32; 3],
        max: [i32; 3],
        edge: &Oriented,
        fill: &Oriented,
        air: AirPolicy,
    ) {
        let [x0, y0, z0] = min;
        let [x1, y1, z1] = max;
        let Some(([cx0, cy0, cz0], [cx1, cy1, cz1])) = self.clipped_box(min, max) else {
            return;
        };
        for y in cy0..=cy1 {
            for x in cx0..=cx1 {
                for z in cz0..=cz1 {
                    if air == AirPolicy::Skip && self.is_air(x, y, z) {
                        continue;
                    }
                    let on_face = y == y0 || y == y1 || x == x0 || x == x1 || z == z0 || z == z1;
                    self.place(if on_face { edge } else { fill }, x, y, z);
                }
            }
        }
    }

    pub(crate) fn clipped_box(&self, min: [i32; 3], max: [i32; 3]) -> Option<([i32; 3], [i32; 3])> {
        let origin = *self.world_pos(0, 0, 0);
        let (clip_min, clip_max) = (*self.clip.min, *self.clip.max);
        let (mut low, mut high) = (min, max);
        for ((low, high), step) in
            low.iter_mut()
                .zip(high.iter_mut())
                .zip([IVec3::X, IVec3::Y, IVec3::Z])
        {
            let delta = *self.world_pos(step.x, step.y, step.z) - origin;
            let (from, sign, clip_low, clip_high) = if delta.x != 0 {
                (origin.x, delta.x, clip_min.x, clip_max.x)
            } else if delta.y != 0 {
                (origin.y, delta.y, clip_min.y, clip_max.y)
            } else {
                (origin.z, delta.z, clip_min.z, clip_max.z)
            };
            let (first, last) = if sign > 0 {
                (clip_low - from, clip_high - from)
            } else {
                (from - clip_high, from - clip_low)
            };
            *low = (*low).max(first);
            *high = (*high).min(last);
        }
        low.iter()
            .zip(&high)
            .all(|(low, high)| low <= high)
            .then_some((low, high))
    }

    pub(crate) fn solid(&mut self, state: &Oriented, min: [i32; 3], max: [i32; 3]) {
        self.generate_box(min, max, state, state, AirPolicy::Place);
    }

    pub(crate) fn generate_selected_box<'s>(
        &mut self,
        min: [i32; 3],
        max: [i32; 3],
        air: AirPolicy,
        mut select: impl FnMut(bool, &mut R) -> &'s Oriented,
    ) {
        let [x0, y0, z0] = min;
        let [x1, y1, z1] = max;
        for y in y0..=y1 {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    if air == AirPolicy::Skip && self.is_air(x, y, z) {
                        continue;
                    }
                    let edge = y == y0 || y == y1 || x == x0 || x == x1 || z == z0 || z == z1;
                    let state = select(edge, self.site.rng);
                    self.place(state, x, y, z);
                }
            }
        }
    }

    pub(crate) fn generate_maybe_box(
        &mut self,
        probability: f32,
        min: [i32; 3],
        max: [i32; 3],
        edge: &Oriented,
        fill: &Oriented,
        air: AirPolicy,
        containment: Containment,
    ) {
        let [x0, y0, z0] = min;
        let [x1, y1, z1] = max;
        for y in y0..=y1 {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    if self.site.rng.next_f32() > probability
                        || (air == AirPolicy::Skip && self.is_air(x, y, z))
                        || (containment == Containment::Inside && !self.is_interior(x, y, z))
                    {
                        continue;
                    }
                    let inside = y != y0 && y != y1 && x != x0 && x != x1 && z != z0 && z != z1;
                    self.place(if inside { fill } else { edge }, x, y, z);
                }
            }
        }
    }

    pub(crate) fn maybe_generate_block(
        &mut self,
        probability: f32,
        x: i32,
        y: i32,
        z: i32,
        state: &Oriented,
    ) {
        if self.site.rng.next_f32() < probability {
            self.place(state, x, y, z);
        }
    }

    pub(crate) fn upper_half_sphere(
        &mut self,
        min: [i32; 3],
        max: [i32; 3],
        fill: &Oriented,
        air: AirPolicy,
    ) {
        let [x0, y0, z0] = min;
        let [x1, y1, z1] = max;
        let diag_x = (x1 - x0 + 1) as f32;
        let diag_y = (y1 - y0 + 1) as f32;
        let diag_z = (z1 - z0 + 1) as f32;
        let centre_x = x0 as f32 + diag_x / 2.0;
        let centre_z = z0 as f32 + diag_z / 2.0;
        let Some(([cx0, cy0, cz0], [cx1, cy1, cz1])) = self.clipped_box(min, max) else {
            return;
        };
        for y in cy0..=cy1 {
            let dy = (y - y0) as f32 / diag_y;
            for x in cx0..=cx1 {
                let dx = (x as f32 - centre_x) / (diag_x * 0.5);
                for z in cz0..=cz1 {
                    let dz = (z as f32 - centre_z) / (diag_z * 0.5);
                    if air == AirPolicy::Skip && self.is_air(x, y, z) {
                        continue;
                    }
                    if dx * dx + dy * dy + dz * dz <= 1.05 {
                        self.place(fill, x, y, z);
                    }
                }
            }
        }
    }

    pub(crate) fn fill_column_down(
        &mut self,
        replaceable: &StateMask,
        state: VoxelId,
        x: i32,
        start_y: i32,
        z: i32,
    ) {
        let mut pos = self.world_pos(x, start_y, z);
        if !self.clip.is_inside(pos) {
            return;
        }
        let floor = self.site.volume.extent().min_y + 1;
        while self.site.holds(replaceable, pos) && pos.y > floor {
            self.site.set(pos, state);
            pos.y -= 1;
        }
    }

    pub(crate) fn is_interior(&mut self, x: i32, y: i32, z: i32) -> bool {
        let pos = self.world_pos(x, y + 1, z);
        self.clip.is_inside(pos)
            && pos.y < self.site.height(HeightmapName::OceanFloorWg, pos.x, pos.z)
    }

    pub(crate) fn create_chest(
        &mut self,
        chest: &ChestStates,
        x: i32,
        y: i32,
        z: i32,
        loot_table: ResourceKey<'static, mcrs_minecraft_loot::registry_keys::LootTable>,
    ) -> bool {
        let pos = self.world_pos(x, y, z);
        if !self.clip.is_inside(pos) || self.site.holds(&chest.states, pos) {
            return false;
        }
        let state = reorient(&chest.facing, &chest.states, &mut self.site, pos);
        self.site.set(pos, state);
        let seed = self.site.rng.next_java_long();
        self.site
            .add_block_entity(TypedBlockEntity::chest(pos, loot_table.to_string(), seed));
        true
    }

    pub(crate) fn create_dispenser(
        &mut self,
        dispenser: &Oriented,
        dispenser_states: &StateMask,
        x: i32,
        y: i32,
        z: i32,
        loot_table: ResourceKey<'static, mcrs_minecraft_loot::registry_keys::LootTable>,
    ) -> bool {
        let pos = self.world_pos(x, y, z);
        if !self.clip.is_inside(pos) || self.site.holds(dispenser_states, pos) {
            return false;
        }
        self.place(dispenser, x, y, z);
        let seed = self.site.rng.next_java_long();
        self.site
            .add_block_entity(TypedBlockEntity::Dispenser(ContainerData::looted(
                pos,
                loot_table.to_string(),
                seed,
            )));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_random::legacy::LegacyRandom;
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, mask_of};
    use mcrs_minecraft_worldgen_fixtures::BoxRegion;

    const AIR: VoxelId = VoxelId(0);
    const STONE: VoxelId = VoxelId(1);
    const BRICK: VoxelId = VoxelId(2);

    fn region() -> BoxRegion {
        let mut region = BoxRegion::new(BlockPos::new(0, 0, 0), BlockPos::new(31, 31, 31), AIR)
            .floor(9, STONE)
            .with_height(|_, _, _, _| 10);
        region.world.air_states = mask_of([AIR]);
        region
    }

    fn canvas<'a>(
        site: Site<'a, BoxRegion, LegacyRandom>,
        spawns: &'a mut Vec<GeneratedEntity>,
        orientation: Orientation,
    ) -> PieceCanvas<'a, BoxRegion, LegacyRandom> {
        PieceCanvas {
            site,
            spawns,
            bounds: PieceBox {
                min: BlockPos::new(8, 10, 8),
                max: BlockPos::new(23, 20, 23),
            },
            orientation: Some(orientation),
            clip: BoundingBox {
                min: BlockPos::new(0, 1, 0),
                max: BlockPos::new(15, 31, 31),
            },
            keep: None,
        }
    }

    #[test]
    fn writes_are_oriented_and_clipped() {
        let mut region = region();
        let world = region.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut rng = LegacyRandom::new(0);
        let mut spawns = Vec::new();
        let brick = Oriented([BRICK; 4]);
        let mut east = canvas(
            Site {
                volume: &mut region,
                states: &world,
                denied: &mut denied,
                rng: &mut rng,
            },
            &mut spawns,
            Orientation::East,
        );
        east.generate_box([0, 0, 0], [3, 0, 3], &brick, &brick, AirPolicy::Place);
        let writes = region.writes.len();
        assert_eq!(
            writes, 16,
            "the east box lands in x 8..=11, inside the clip"
        );
        let mut north = canvas(
            Site {
                volume: &mut region,
                states: &world,
                denied: &mut denied,
                rng: &mut rng,
            },
            &mut spawns,
            Orientation::North,
        );
        north.generate_box([10, 0, 0], [13, 0, 3], &brick, &brick, AirPolicy::Place);
        assert_eq!(region.writes.len(), writes, "x 18..=21 is past the clip");
    }

    #[test]
    fn the_column_fills_down_through_air_only() {
        let mut region = region();
        let world = region.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut rng = LegacyRandom::new(0);
        let mut spawns = Vec::new();
        let mut canvas = canvas(
            Site {
                volume: &mut region,
                states: &world,
                denied: &mut denied,
                rng: &mut rng,
            },
            &mut spawns,
            Orientation::North,
        );
        canvas.fill_column_down(&mask_of([AIR]), BRICK, 2, 5, 2);
        let column: Vec<i32> = region.writes.iter().map(|(pos, _)| pos.y).collect();
        assert_eq!(column, vec![15, 14, 13, 12, 11, 10]);
    }

    #[test]
    fn interior_and_sphere_follow_the_reference_shape() {
        let mut region = region();
        let world = region.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut rng = LegacyRandom::new(0);
        let mut spawns = Vec::new();
        let brick = Oriented([BRICK; 4]);
        let mut canvas = canvas(
            Site {
                volume: &mut region,
                states: &world,
                denied: &mut denied,
                rng: &mut rng,
            },
            &mut spawns,
            Orientation::North,
        );
        assert!(
            !canvas.is_interior(0, 0, 0),
            "y 11 is above the height of 10"
        );
        assert!(canvas.is_interior(0, -3, 0));
        canvas.upper_half_sphere([0, 0, 0], [4, 4, 4], &brick, AirPolicy::Place);
        assert_eq!(region.writes.len(), 76);
    }

    #[test]
    fn the_maybe_box_draws_once_per_cell() {
        let mut region = region();
        let world = region.world.clone();
        let mut denied = DeniedAccesses::default();
        let brick = Oriented([BRICK; 4]);
        let mut rng = LegacyRandom::new(3);
        let mut replay = rng.clone();
        let mut spawns = Vec::new();
        let mut canvas = canvas(
            Site {
                volume: &mut region,
                states: &world,
                denied: &mut denied,
                rng: &mut rng,
            },
            &mut spawns,
            Orientation::South,
        );
        canvas.generate_maybe_box(
            0.5,
            [0, 0, 0],
            [2, 1, 2],
            &brick,
            &brick,
            AirPolicy::Place,
            Containment::Inside,
        );
        for _ in 0..18 {
            replay.next_f32();
        }
        assert_eq!(rng, replay);
        assert!(
            region.writes.is_empty(),
            "nothing above the height is interior"
        );
    }
}
