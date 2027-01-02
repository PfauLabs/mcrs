use std::ops::ControlFlow;

use mcrs_minecraft_volume::{
    Missing, SectionBox, SectionVolume, Unavailable, VisitOptions, VisitOrder,
};
use mcrs_minecraft_volume_paletted::SparseVolume;
use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox, SectionPos};

fn stone() -> BlockStateId {
    BlockStateId::checked(1, 3).expect("a listed state")
}

fn world(held: &[(i32, i32, i32)]) -> SparseVolume {
    let mut volume = SparseVolume::unbounded();
    for &(x, y, z) in held {
        volume.insert(SectionPos::new(x, y, z), BlockStateId::AIR);
    }
    volume
}

type Seen = Vec<((i32, i32, i32), Result<(), Unavailable>)>;

fn visited(volume: &SparseVolume, area: SectionBox, order: VisitOrder, missing: Missing) -> Seen {
    let mut seen = Vec::new();
    let flow =
        volume.visit_sections::<(), _>(area, VisitOptions { order, missing }, |at, section| {
            seen.push(((at.x, at.y, at.z), section.map(|_| ())));
            ControlFlow::Continue(())
        });
    assert_eq!(flow, ControlFlow::Continue(()));
    seen
}

#[test]
fn a_sparse_visit_walks_only_what_it_holds_in_the_order_asked() {
    let volume = world(&[(1, 0, 0), (0, 1, 0), (0, 0, 1), (5, 0, 0), (0, -9, 0)]);
    let area = SectionBox {
        min: SectionPos::new(0, -1, 0),
        max: SectionPos::new(1, 1, 1),
    };
    assert_eq!(
        visited(&volume, area, VisitOrder::SectionMajor, Missing::Skip),
        vec![
            ((1, 0, 0), Ok(())),
            ((0, 0, 1), Ok(())),
            ((0, 1, 0), Ok(()))
        ]
    );
    assert_eq!(
        visited(&volume, area, VisitOrder::ColumnMajor, Missing::Skip),
        vec![
            ((0, 1, 0), Ok(())),
            ((0, 0, 1), Ok(())),
            ((1, 0, 0), Ok(()))
        ]
    );

    let hole = Err(Unavailable::Unloaded);
    assert_eq!(
        visited(&volume, area, VisitOrder::SectionMajor, Missing::Report),
        vec![
            ((0, -1, 0), hole),
            ((1, -1, 0), hole),
            ((0, -1, 1), hole),
            ((1, -1, 1), hole),
            ((0, 0, 0), hole),
            ((1, 0, 0), Ok(())),
            ((0, 0, 1), Ok(())),
            ((1, 0, 1), hole),
            ((0, 1, 0), Ok(())),
            ((1, 1, 0), hole),
            ((0, 1, 1), hole),
            ((1, 1, 1), hole),
        ]
    );

    let mut calls = 0;
    let options = VisitOptions {
        order: VisitOrder::Any,
        missing: Missing::Skip,
    };
    let stopped = volume.visit_sections(area, options, |at, _| {
        calls += 1;
        assert!(area.contains(at));
        ControlFlow::Break(())
    });
    assert_eq!((stopped, calls), (ControlFlow::Break(()), 1));
}

#[test]
fn a_sparse_visit_stays_inside_the_bounds_and_survives_an_empty_area() {
    let mut volume = SparseVolume::new(BoundingBox {
        min: BlockPos::new(0, 0, 0),
        max: BlockPos::new(31, 15, 15),
    });
    assert!(volume.insert(SectionPos::new(1, 0, 0), stone()));
    assert!(!volume.insert(SectionPos::new(2, 0, 0), stone()));
    let area = SectionBox {
        min: SectionPos::new(0, 0, 0),
        max: SectionPos::new(3, 0, 0),
    };
    assert_eq!(
        visited(&volume, area, VisitOrder::Any, Missing::Skip),
        vec![((1, 0, 0), Ok(()))]
    );
    assert_eq!(
        visited(&volume, area, VisitOrder::SectionMajor, Missing::Report),
        vec![
            ((0, 0, 0), Err(Unavailable::Unloaded)),
            ((1, 0, 0), Ok(())),
            ((2, 0, 0), Err(Unavailable::Outside)),
            ((3, 0, 0), Err(Unavailable::Outside)),
        ]
    );

    let inverted = SectionBox {
        min: SectionPos::new(1, 0, 0),
        max: SectionPos::new(0, 0, 0),
    };
    for missing in [Missing::Skip, Missing::Report] {
        for order in [
            VisitOrder::Any,
            VisitOrder::SectionMajor,
            VisitOrder::ColumnMajor,
        ] {
            assert!(visited(&volume, inverted, order, missing).is_empty());
        }
    }
}
