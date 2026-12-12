use mcrs_minecraft_volume::{BoxVolume, Cursor, Unavailable};
use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox};

fn stone() -> BlockStateId {
    BlockStateId::checked(1, 3).expect("a listed state")
}

#[test]
fn a_cursor_holding_a_cut_section_still_refuses_cells_past_the_bounds() {
    let bounds = BoundingBox {
        min: BlockPos::new(-2, 0, 5),
        max: BlockPos::new(1, 3, 6),
    };
    let volume = BoxVolume::filled(bounds, stone()).expect("small");
    let mut cursor = Cursor::new(&volume);
    assert_eq!(cursor.block(BlockPos::new(-1, 0, 5)), Ok(stone()));
    assert_eq!(
        cursor.block(BlockPos::new(-3, 0, 5)),
        Err(Unavailable::Outside)
    );
}
