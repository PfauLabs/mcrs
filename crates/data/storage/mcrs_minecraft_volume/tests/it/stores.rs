use mcrs_minecraft_volume::{
    Access, BlockVolume, BlockVolumeMut, BoxVolume, Denied, Unavailable, Volume,
};
use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox, SectionPos};

fn stone() -> BlockStateId {
    BlockStateId::checked(1, 3).expect("a listed state")
}

pub(crate) fn cells(volume: &BoxVolume) -> Vec<(BlockPos, BlockStateId)> {
    let BoundingBox { min, max } = volume.bounds();
    (min.y..=max.y)
        .flat_map(|y| (min.z..=max.z).map(move |z| (y, z)))
        .flat_map(|(y, z)| (min.x..=max.x).map(move |x| BlockPos::new(x, y, z)))
        .map(|at| (at, volume.block(at).expect("inside")))
        .collect()
}

#[test]
fn a_box_grants_the_sections_it_touches_but_only_its_own_cells() {
    let bounds = BoundingBox {
        min: BlockPos::new(-2, 0, 5),
        max: BlockPos::new(1, 3, 6),
    };
    let mut volume = BoxVolume::filled(bounds, stone()).expect("small");
    assert_eq!(volume.access(SectionPos::new(-1, 0, 0)), Access::Write);
    assert_eq!(volume.access(SectionPos::new(1, 0, 0)), Access::Outside);

    assert_eq!(
        volume.set_block(BlockPos::new(-2, 3, 6), BlockStateId::AIR),
        Ok(stone())
    );
    assert_eq!(volume.block(BlockPos::new(-2, 3, 6)), Ok(BlockStateId::AIR));
    assert_eq!(
        volume.block(BlockPos::new(2, 0, 5)),
        Err(Unavailable::Outside)
    );
    assert_eq!(
        volume.set_block(BlockPos::new(-3, 0, 5), BlockStateId::AIR),
        Err(Denied::Outside)
    );

    assert_eq!(
        cells(&volume)
            .iter()
            .filter(|(_, state)| *state == BlockStateId::AIR)
            .count(),
        1
    );

    volume.fill_layer(3, BlockStateId::AIR);
    assert_eq!(
        cells(&volume)
            .iter()
            .filter(|(_, state)| *state == BlockStateId::AIR)
            .count(),
        8
    );
}

#[test]
fn a_box_too_large_to_address_is_refused() {
    let bounds = BoundingBox {
        min: BlockPos::new(i32::MIN, i32::MIN, i32::MIN),
        max: BlockPos::new(i32::MAX, i32::MAX, i32::MAX),
    };
    assert!(BoxVolume::filled(bounds, BlockStateId::AIR).is_none());
}

#[test]
fn an_empty_box_grants_no_section() {
    let bounds = BoundingBox {
        min: BlockPos::new(1, 0, 0),
        max: BlockPos::new(0, 0, 0),
    };
    let volume = BoxVolume::filled(bounds, stone()).expect("an empty box is addressable");
    assert_eq!(volume.access(SectionPos::new(0, 0, 0)), Access::Outside);
}
