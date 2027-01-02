use glam::IVec3;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_value_provider::IntProvider;
use mcrs_minecraft_worldgen_feature::placer::{
    DecoratorBuffers, Site, TreeBuffers, WorldGenVolume,
};
use mcrs_voxel::BlockPos;

use std::sync::Arc;

use mcrs_minecraft_worldgen_tree_place::decorator::{
    CompiledTreeDecorator, DecoratorContext, TreeSink,
};
use mcrs_minecraft_worldgen_tree_place::provider::StateProvider;
use mcrs_minecraft_worldgen_tree_place::tree_tables::TreeTables;

const MAX_FALL_HEIGHT: i32 = 6;
const MAX_GROUND_GAP: i32 = 2;

#[derive(Clone, Debug)]
pub struct CompiledFallenTree {
    pub trunk_provider: StateProvider,
    pub log_length: IntProvider,
    pub stump_decorators: Vec<CompiledTreeDecorator>,
    pub log_decorators: Vec<CompiledTreeDecorator>,
    pub tables: Arc<TreeTables>,
}

pub fn place_fallen_tree<W: WorldGenVolume>(
    tree: &CompiledFallenTree,
    site: &mut Site<'_, W>,
    sink: &mut impl TreeSink<W>,
    buffers: &mut TreeBuffers,
    origin: BlockPos,
) -> bool {
    let TreeBuffers {
        logs, decorator, ..
    } = buffers;
    let stump = place_log(tree, site, origin, None);
    decorate(
        tree,
        &tree.stump_decorators,
        site,
        sink,
        &[stump],
        decorator,
    );

    let direction = Direction::HORIZONTAL
        .get(site.rng.next_i32_bound(4) as usize)
        .copied()
        .unwrap_or(Direction::North);
    let log_length = tree.log_length.sample(site.rng) - 2;
    let mut start = origin + direction.normal() * (2 + site.rng.next_i32_bound(2));

    start.y += 1;
    for _ in 0..MAX_FALL_HEIGHT {
        if is_valid(tree, site, start) && is_over_solid_ground(site, start) {
            break;
        }
        start.y -= 1;
    }

    if !can_place_entire_log(tree, site, log_length, start, direction) {
        return true;
    }

    logs.clear();
    let mut pos = start;
    for _ in 0..log_length {
        logs.push(place_log(tree, site, pos, Some(direction)));
        pos += direction.normal();
    }
    decorate(tree, &tree.log_decorators, site, sink, logs, decorator);
    true
}

fn place_log<W: WorldGenVolume>(
    tree: &CompiledFallenTree,
    site: &mut Site<'_, W>,
    pos: BlockPos,
    sideways: Option<Direction>,
) -> BlockPos {
    let state = tree.trunk_provider.state(site, pos);
    let state = match sideways {
        Some(direction) => tree.tables.states.with_axis(state, direction.axis()),
        None => state,
    };
    site.set(pos, state);
    pos
}

fn is_valid<W: WorldGenVolume>(
    tree: &CompiledFallenTree,
    site: &mut Site<'_, W>,
    pos: BlockPos,
) -> bool {
    site.holds(&tree.tables.states.valid_tree_pos, pos)
}

fn is_over_solid_ground<W: WorldGenVolume>(site: &mut Site<'_, W>, pos: BlockPos) -> bool {
    let below = site.get(pos - IVec3::Y);
    site.states.sturdy_up.contains(below.0 as usize)
}

fn can_place_entire_log<W: WorldGenVolume>(
    tree: &CompiledFallenTree,
    site: &mut Site<'_, W>,
    log_length: i32,
    start: BlockPos,
    direction: Direction,
) -> bool {
    let mut gap = 0;
    let mut pos = start;
    for _ in 0..log_length {
        if !is_valid(tree, site, pos) {
            return false;
        }
        if is_over_solid_ground(site, pos) {
            gap = 0;
        } else {
            gap += 1;
            if gap > MAX_GROUND_GAP {
                return false;
            }
        }
        pos += direction.normal();
    }
    true
}

fn decorate<W: WorldGenVolume>(
    tree: &CompiledFallenTree,
    decorators: &[CompiledTreeDecorator],
    site: &mut Site<'_, W>,
    sink: &mut impl TreeSink<W>,
    logs: &[BlockPos],
    buffers: &mut DecoratorBuffers,
) {
    if decorators.is_empty() {
        return;
    }
    let mut context = DecoratorContext::new(site, &tree.tables, sink, logs, &[], &[], buffers);
    for decorator in decorators {
        decorator.place(&mut context);
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_block::StateMask;
    use mcrs_minecraft_worldgen_feature::placer::Site;
    use mcrs_minecraft_worldgen_feature::placer::mask_of;
    use mcrs_minecraft_worldgen_tree_place::decorator::TreeSink;
    use mcrs_minecraft_worldgen_tree_place::tree_tables::LeafDistances;
    use std::sync::Arc;

    use mcrs_minecraft_chunk::VoxelId;
    use mcrs_minecraft_random::worldgen::WorldgenRandom;
    use mcrs_minecraft_value_provider::DispatchedIntProvider;

    use super::*;
    use mcrs_minecraft_worldgen_feature::placer::BoxRegion;
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, WorldStates};
    use mcrs_minecraft_worldgen_fixtures::AIR;
    use mcrs_minecraft_worldgen_tree_place::tree_tables::TreePalette;
    use mcrs_minecraft_worldgen_tree_place::trunk::TreeStates;

    struct NoMoss;

    impl<W> TreeSink<W> for NoMoss {
        fn moss_patch(&mut self, _site: &mut Site<'_, W>, _at: BlockPos) {}
    }

    const DIRT: VoxelId = VoxelId(1);
    const LOG: VoxelId = VoxelId(2);

    fn fixture() -> (CompiledFallenTree, BoxRegion) {
        let states = TreeStates {
            valid_tree_pos: mask_of([AIR]),
            logs: mask_of([LOG]),
            air_or_leaves: mask_of([AIR]),
            persistent: StateMask::default(),
            ..TreeStates::default()
        };

        let tree = CompiledFallenTree {
            trunk_provider: StateProvider::Weighted(vec![(LOG, 1)]),
            log_length: IntProvider::Dispatched(DispatchedIntProvider::Uniform {
                min_inclusive: 4,
                max_inclusive: 7,
            }),
            stump_decorators: Vec::new(),
            log_decorators: Vec::new(),
            tables: Arc::new(TreeTables {
                states,
                palette: palette(),
                leaf_distance: LeafDistances::default(),
            }),
        };

        let mut volume = BoxRegion {
            world: WorldStates {
                air_states: mask_of([AIR]),
                replaceable: mask_of([AIR]),
                solid_render: mask_of([DIRT, LOG]),
                sturdy_up: mask_of([DIRT]),
                ..WorldStates::default()
            },
            ..BoxRegion::arena()
        };
        for x in -8..=8 {
            for z in -8..=8 {
                volume.seed(BlockPos::new(x, 63, z), DIRT);
            }
        }
        (tree, volume)
    }

    fn palette() -> TreePalette {
        TreePalette {
            vines: StateMask::default(),
            shelf_mushrooms: StateMask::default(),
            vine_side: [AIR; 4],
            bee_nest: AIR,
            cocoa: [[AIR; 4]; 3],
            shelf_mushroom: [[AIR; 4]; 2],
            pale_hanging_moss: [AIR; 2],
            creaking_heart: AIR,
        }
    }

    const ORIGIN: BlockPos = BlockPos::new(0, 64, 0);

    #[test]
    fn a_fallen_tree_lays_a_stump_and_a_log_and_spends_the_draws_in_that_order() {
        let (tree, mut volume) = fixture();
        let mut rng = WorldgenRandom::new(1234);
        let mut entities = NoMoss;
        let world = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut site = Site {
            volume: &mut volume,
            states: &world,
            denied: &mut denied,
            rng: &mut rng,
        };
        assert!(place_fallen_tree(
            &tree,
            &mut site,
            &mut entities,
            &mut TreeBuffers::default(),
            ORIGIN,
        ));

        let mut replay = WorldgenRandom::new(1234);
        replay.next_i32_bound(1);
        let direction = Direction::HORIZONTAL[replay.next_i32_bound(4) as usize];
        let log_length = 4 + replay.next_i32_bound(4) - 2;
        let gap = 2 + replay.next_i32_bound(2);
        for _ in 0..log_length {
            replay.next_i32_bound(1);
        }
        assert_eq!(
            rng, replay,
            "one provider draw per log, and three of its own"
        );

        assert_eq!(volume.voxel_in_area(ORIGIN), LOG, "the stump");
        let start = ORIGIN + direction.normal() * gap;
        for step in 0..log_length {
            let at = start + direction.normal() * step;
            assert_eq!(
                volume.voxel_in_area(at),
                LOG,
                "the log at {step} of {log_length}"
            );
            assert_eq!(at.y, 64, "the log rests on the ground it searched down to");
        }
        assert!(volume.block_entities.is_empty());
    }

    #[test]
    fn a_log_over_a_hole_is_refused_and_the_stump_stays() {
        let (mut tree, mut volume) = fixture();
        tree.log_length = IntProvider::Constant(7);
        volume.clear();
        volume.seed(BlockPos::new(0, 63, 0), DIRT);

        let mut rng = WorldgenRandom::new(1234);
        let mut entities = NoMoss;
        let world = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut site = Site {
            volume: &mut volume,
            states: &world,
            denied: &mut denied,
            rng: &mut rng,
        };
        assert!(place_fallen_tree(
            &tree,
            &mut site,
            &mut entities,
            &mut TreeBuffers::default(),
            ORIGIN,
        ));
        assert_eq!(volume.voxel_in_area(ORIGIN), LOG);
        assert_eq!(
            volume.writes.len(),
            1,
            "only the stump: {:?}",
            volume.writes
        );
    }
}
