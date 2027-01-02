use glam::IVec3;
use mcrs_minecraft_block::StateMask;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_value_provider::IntProvider;
use mcrs_minecraft_worldgen_feature::placer::{Site, WorldGenVolume};
use mcrs_voxel::BlockPos;

use crate::provider::StateProvider;
use crate::trunk::TreeContext;

#[derive(Clone, Debug)]
pub struct AboveRootPlacement {
    pub provider: StateProvider,
    pub chance: f32,
}

#[derive(Clone, Debug)]
pub struct MangroveRoots {
    pub trunk_offset_y: IntProvider,
    pub root_provider: StateProvider,
    pub above_root_placement: Option<AboveRootPlacement>,
    pub can_grow_through: StateMask,
    pub muddy_roots_in: StateMask,
    pub muddy_roots_provider: StateProvider,
    pub max_root_width: i32,
    pub max_root_length: i32,
    pub random_skew_chance: f32,
}

#[derive(Clone, Copy)]
struct RootRay {
    direction: Direction,
    origin: BlockPos,
    branch_start: usize,
}

impl MangroveRoots {
    pub(crate) fn trunk_origin(&self, rng: &mut WorldgenRandom, origin: BlockPos) -> BlockPos {
        origin + IVec3::Y * self.trunk_offset_y.sample(rng)
    }

    pub(crate) fn place_roots<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        origin: BlockPos,
        trunk_origin: BlockPos,
    ) -> bool {
        let mut column = origin;
        while column.y < trunk_origin.y {
            if !self.can_place_root(cx, site, column) {
                return false;
            }
            column.y += 1;
        }

        let simulated = self.simulate_all_roots(cx, site, trunk_origin);
        if simulated {
            let candidates = cx.take_root_candidates();
            for &pos in &candidates {
                self.place_root(cx, site, pos);
            }
            cx.restore_root_candidates(candidates);
        }
        simulated
    }

    fn simulate_all_roots<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        trunk_origin: BlockPos,
    ) -> bool {
        cx.push_root_candidate(trunk_origin - IVec3::Y);
        for direction in Direction::HORIZONTAL {
            let side = trunk_origin + direction.normal();
            let ray = RootRay {
                direction,
                origin: trunk_origin,
                branch_start: cx.root_candidate_count(),
            };
            if !self.simulate_roots(cx, site, side, ray, 0) {
                return false;
            }
            cx.push_root_candidate(side);
        }
        true
    }

    fn can_place_root<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        pos: BlockPos,
    ) -> bool {
        cx.is_valid_tree_pos(site, pos) || site.holds(&self.can_grow_through, pos)
    }

    fn simulate_roots<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        pos: BlockPos,
        ray: RootRay,
        layer: i32,
    ) -> bool {
        let length = cx.root_candidate_count().saturating_sub(ray.branch_start);
        if layer == self.max_root_length || length as i32 > self.max_root_length {
            return false;
        }
        for next in self
            .potential_root_positions(site.rng, pos, ray.direction, ray.origin)
            .into_iter()
            .flatten()
        {
            if self.can_place_root(cx, site, next) {
                cx.push_root_candidate(next);
                if !self.simulate_roots(cx, site, next, ray, layer + 1) {
                    return false;
                }
            }
        }
        true
    }

    fn potential_root_positions(
        &self,
        rng: &mut WorldgenRandom,
        pos: BlockPos,
        direction: Direction,
        root_origin: BlockPos,
    ) -> [Option<BlockPos>; 2] {
        let below = pos - IVec3::Y;
        let next_to = pos + direction.normal();
        let width = (*pos - *root_origin).abs().element_sum();
        if width > self.max_root_width - 3 && width <= self.max_root_width {
            if rng.next_f32() < self.random_skew_chance {
                [Some(below), Some(next_to - IVec3::Y)]
            } else {
                [Some(below), None]
            }
        } else if width > self.max_root_width || rng.next_f32() < self.random_skew_chance {
            [Some(below), None]
        } else if rng.next_bool() {
            [Some(next_to), None]
        } else {
            [Some(below), None]
        }
    }

    fn place_root<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        pos: BlockPos,
    ) {
        if site.holds(&self.muddy_roots_in, pos) {
            cx.place_root(site, &self.muddy_roots_provider, pos);
            return;
        }
        if !self.can_place_root(cx, site, pos) {
            return;
        }
        cx.place_root(site, &self.root_provider, pos);
        let Some(above) = &self.above_root_placement else {
            return;
        };
        let up = pos + IVec3::Y;
        if site.rng.next_f32() < above.chance && site.is_air(up) {
            cx.place_root(site, &above.provider, up);
        }
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_worldgen_feature::placer::mask_of;

    use mcrs_minecraft_random::worldgen::WorldgenRandom;
    use mcrs_minecraft_value_provider::IntProvider;

    use super::*;
    use crate::trunk::TreeStates;
    use mcrs_minecraft_chunk::VoxelId;
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, Site, TreeBuffers, WorldStates};
    use mcrs_minecraft_worldgen_fixtures::AIR;
    use mcrs_minecraft_worldgen_fixtures::BoxRegion;

    const MUD: VoxelId = VoxelId(1);
    const STONE: VoxelId = VoxelId(2);
    const ROOT: VoxelId = VoxelId(3);
    const MUDDY_ROOT: VoxelId = VoxelId(4);
    const MOSS: VoxelId = VoxelId(5);

    fn placer() -> MangroveRoots {
        MangroveRoots {
            trunk_offset_y: IntProvider::Constant(1),
            root_provider: StateProvider::Simple(ROOT),
            above_root_placement: Some(AboveRootPlacement {
                provider: StateProvider::Simple(MOSS),
                chance: 0.5,
            }),
            can_grow_through: mask_of([MUD]),
            muddy_roots_in: mask_of([MUD]),
            muddy_roots_provider: StateProvider::Simple(MUDDY_ROOT),
            max_root_width: 8,
            max_root_length: 15,
            random_skew_chance: 0.2,
        }
    }

    fn states() -> TreeStates {
        TreeStates {
            valid_tree_pos: mask_of([AIR]),
            logs: StateMask::default(),
            air_or_leaves: mask_of([AIR]),
            persistent: StateMask::default(),
            ..TreeStates::default()
        }
    }

    fn volume() -> BoxRegion {
        let mut volume = BoxRegion {
            world: WorldStates {
                air_states: mask_of([AIR]),
                replaceable: mask_of([AIR]),
                solid_render: mask_of([STONE, MUD]),
                ..WorldStates::default()
            },
            ..BoxRegion::arena()
        };
        for x in -16..=16 {
            for z in -16..=16 {
                volume.seed(BlockPos::new(x, 64, z), MUD);
                for y in 60..64 {
                    volume.seed(BlockPos::new(x, y, z), STONE);
                }
            }
        }
        volume
    }

    const ORIGIN: BlockPos = BlockPos::new(0, 65, 0);

    #[test]
    fn the_roots_reach_the_mud_and_are_written_in_simulation_order() {
        let mut volume = volume();
        let placer = placer();
        let states = states();
        let provider = StateProvider::Simple(AIR);
        let world = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut rng = WorldgenRandom::new(99);
        let mut site = Site {
            volume: &mut volume,
            states: &world,
            denied: &mut denied,
            rng: &mut rng,
        };
        let mut buffers = TreeBuffers::default();
        let mut cx = TreeContext::new(&states, &provider, &provider, &provider, &mut buffers);

        let trunk_origin = placer.trunk_origin(site.rng, ORIGIN);
        assert_eq!(trunk_origin, BlockPos::new(0, 66, 0));

        assert!(
            placer.place_roots(&mut cx, &mut site, ORIGIN, trunk_origin),
            "the column above the origin is free"
        );
        let roots = &buffers.roots;

        assert_eq!(
            roots[0],
            trunk_origin - IVec3::Y,
            "the cell under the trunk is written first"
        );
        assert!(
            roots.len() >= 5,
            "one under the trunk and one per horizontal at least: {roots:?}"
        );
        for pos in roots {
            let state = volume.voxel_in_area(*pos);
            assert!(
                matches!(state, ROOT | MUDDY_ROOT | MOSS),
                "{pos:?} carries {state:?}"
            );
        }
        assert!(
            roots.iter().any(|pos| pos.y == 64),
            "a branch reached the mud: {roots:?}"
        );
        assert!(
            roots
                .iter()
                .all(|pos| pos.y <= 66 || volume.voxel_in_area(*pos) == MOSS),
            "nothing is written above the trunk's own cell but moss: {roots:?}"
        );
    }

    #[test]
    fn a_blocked_column_refuses_and_writes_nothing() {
        let mut volume = volume();
        volume.seed(BlockPos::new(0, 65, 0), STONE);
        let placer = placer();
        let states = states();
        let provider = StateProvider::Simple(AIR);
        let world = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut rng = WorldgenRandom::new(99);
        let before = rng.clone();
        let mut site = Site {
            volume: &mut volume,
            states: &world,
            denied: &mut denied,
            rng: &mut rng,
        };
        let mut buffers = TreeBuffers::default();
        let mut cx = TreeContext::new(&states, &provider, &provider, &provider, &mut buffers);
        assert!(!placer.place_roots(&mut cx, &mut site, ORIGIN, BlockPos::new(0, 67, 0)));
        assert_eq!(rng, before, "the column check draws nothing");
        assert!(volume.writes.is_empty());
    }
}
