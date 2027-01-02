use glam::DVec3;
use mcrs_minecraft_collision_shape::{BlockFlags, CollisionTable};
use mcrs_minecraft_pose::Dimensions;
use mcrs_minecraft_volume::{BlockVolume, PaletteBuffer, SectionBlocks, Unavailable};
use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox, LocalPos, SectionPos};

const UNPREDICTED: BlockFlags = BlockFlags::FLUID
    .union(BlockFlags::COARSE_NEAR)
    .union(BlockFlags::COARSE_PISTON)
    .union(BlockFlags::OFF_GRID);

const LONGEST_FOLLOWED_MOVE: f64 = 8.0;

pub(crate) fn near_zone(start: DVec3, end: Option<DVec3>, dimensions: Dimensions) -> BoundingBox {
    let end = end
        .filter(|end| end.distance(start) < LONGEST_FOLLOWED_MOVE)
        .unwrap_or(start);
    let side = f64::from(dimensions.width) * 0.5 + 1.0;
    BoundingBox {
        min: BlockPos::from(start.min(end) - DVec3::new(side, 2.0, side)),
        max: BlockPos::from(
            start.max(end) + DVec3::new(side, f64::from(dimensions.height) + 1.0, side),
        ),
    }
}

pub(crate) fn blocks_of(zone: BoundingBox) -> impl Iterator<Item = BlockPos> {
    (zone.min.y..=zone.max.y).flat_map(move |y| {
        (zone.min.z..=zone.max.z)
            .flat_map(move |z| (zone.min.x..=zone.max.x).map(move |x| BlockPos::new(x, y, z)))
    })
}

pub(crate) fn has_unpredicted_block<V: BlockVolume>(
    blocks: &V,
    table: &CollisionTable,
    zone: BoundingBox,
) -> bool {
    let unpredicted = |state: BlockStateId| table.state(state).flags.intersects(UNPREDICTED);
    let (low, high) = (SectionPos::from(zone.min), SectionPos::from(zone.max));
    (low.y..=high.y)
        .flat_map(|y| (low.z..=high.z).map(move |z| (y, z)))
        .flat_map(|(y, z)| (low.x..=high.x).map(move |x| SectionPos::new(x, y, z)))
        .any(|at| match blocks.section(at) {
            Ok(section) => {
                let mut buffer = PaletteBuffer::default();
                let listed = section
                    .palette(&mut buffer)
                    .iter()
                    .any(|(state, _)| unpredicted(state));
                listed
                    && blocks_of(zone)
                        .filter(|&block| SectionPos::from(block) == at)
                        .any(|block| unpredicted(section.get(LocalPos::from(block))))
            }
            Err(Unavailable::Outside) => false,
            Err(Unavailable::Unloaded | Unavailable::Foreign) => true,
        })
}
