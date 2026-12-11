use mcrs_minecraft_volume::{Access, BlockVolume, BlockVolumeMut, Denied, Unavailable, Volume};
use mcrs_minecraft_volume_paletted::SparseVolume;
use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox, SectionPos};

fn stone() -> BlockStateId {
    BlockStateId::checked(1, 3).expect("a listed state")
}

#[test]
fn a_sparse_volume_answers_absent_sections_as_unloaded_even_at_the_extremes() {
    let mut volume = SparseVolume::unbounded();
    let far = BlockPos::new(i32::MAX, i32::MIN, i32::MAX);
    let section = SectionPos::from(far);
    assert_eq!(volume.access(section), Access::Unloaded);
    assert_eq!(volume.block(far), Err(Unavailable::Unloaded));
    assert_eq!(volume.set_block(far, stone()), Err(Denied::Unloaded));

    volume.insert(section, BlockStateId::AIR);
    assert_eq!(volume.access(section), Access::Write);
    assert_eq!(volume.set_block(far, stone()), Ok(BlockStateId::AIR));
    assert_eq!(volume.set_block(far, BlockStateId::AIR), Ok(stone()));
    assert!(volume.remove(section));
    assert_eq!(volume.block(far), Err(Unavailable::Unloaded));
}

#[test]
fn a_sparse_volume_holds_only_sections_wholly_inside_its_bounds() {
    let mut volume = SparseVolume::new(BoundingBox {
        min: BlockPos::new(0, 0, 0),
        max: BlockPos::new(19, 15, 15),
    });
    assert!(volume.insert(SectionPos::new(0, 0, 0), stone()));
    assert!(!volume.insert(SectionPos::new(1, 0, 0), stone()));
    assert!(!volume.insert(SectionPos::new(2, 0, 0), stone()));
    assert_eq!(volume.len(), 1);

    assert_eq!(volume.block(BlockPos::new(15, 0, 0)), Ok(stone()));
    assert_eq!(volume.access(SectionPos::new(1, 0, 0)), Access::Unloaded);
    assert_eq!(
        volume.block(BlockPos::new(19, 0, 0)),
        Err(Unavailable::Unloaded)
    );
    assert_eq!(
        volume.block(BlockPos::new(20, 0, 0)),
        Err(Unavailable::Outside)
    );
    assert_eq!(volume.access(SectionPos::new(2, 0, 0)), Access::Outside);
    assert_eq!(
        volume.section(SectionPos::new(2, 0, 0)).err(),
        Some(Unavailable::Outside)
    );
    assert_eq!(
        volume.set_block(BlockPos::new(19, 0, 0), BlockStateId::AIR),
        Err(Denied::Unloaded)
    );
    assert_eq!(
        volume.set_block(BlockPos::new(20, 0, 0), BlockStateId::AIR),
        Err(Denied::Outside)
    );
}
