use mcrs_minecraft_volume::{
    Access, AccessPolicy, BlockVolume, BlockVolumeMut, BoxVolume, Cursor, Restricted, Unavailable,
    Volume, VoxelStore, VoxelStoreMut,
};
use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox, SectionPos};

use crate::access::WEAKEST_FIRST;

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

struct Fixed(Access);

impl Volume for Fixed {
    fn bounds(&self) -> BoundingBox {
        BoundingBox {
            min: BlockPos::new(i32::MIN, i32::MIN, i32::MIN),
            max: BlockPos::new(i32::MAX, i32::MAX, i32::MAX),
        }
    }

    fn access(&self, _: SectionPos) -> Access {
        self.0
    }
}

impl VoxelStore for Fixed {
    fn voxel(&self, _: BlockPos) -> BlockStateId {
        stone()
    }
}

impl VoxelStoreMut for Fixed {
    fn set_voxel(&mut self, _: BlockPos, _: BlockStateId) -> BlockStateId {
        stone()
    }
}

struct Policy(Access);

impl AccessPolicy for Policy {
    fn access(&self, _: SectionPos) -> Access {
        self.0
    }
}

#[test]
fn a_restriction_answers_the_weaker_of_store_and_policy() {
    let at = BlockPos::new(3, -70, 9);
    for store in WEAKEST_FIRST {
        for policy in WEAKEST_FIRST {
            let met = store.meet(policy);
            let mut inner = Fixed(store);
            let mut view = Restricted::new(&mut inner, Policy(policy));
            let case = format!("store {store:?}, policy {policy:?}");
            assert_eq!(view.access(SectionPos::from(at)), met, "{case}");
            assert_eq!(view.block(at), met.check_read().map(|()| stone()), "{case}");
            assert_eq!(
                view.set_block(at, BlockStateId::AIR),
                met.check_write().map(|()| stone()),
                "{case}"
            );
        }
    }
}
