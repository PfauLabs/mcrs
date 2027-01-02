use mcrs_minecraft_volume::{
    BlockVolume, BlockVolumeMut, BoxVolume, SectionBlocks, SectionBlocksMut, SectionBox,
    VisitOrder, Volume,
};
use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox, LocalPos, SectionPos};

use crate::stores::cells;

fn stone() -> BlockStateId {
    BlockStateId::checked(1, 3).expect("a listed state")
}

fn ore() -> BlockStateId {
    BlockStateId::checked(2, 3).expect("a listed state")
}

#[test]
fn a_section_box_walks_section_major_or_column_major() {
    let area = SectionBox {
        min: SectionPos::new(0, -1, 0),
        max: SectionPos::new(1, 0, 1),
    };
    let section_major: Vec<_> = area
        .iter(VisitOrder::SectionMajor)
        .map(|s| (s.x, s.y, s.z))
        .collect();
    assert_eq!(&section_major[..3], &[(0, -1, 0), (1, -1, 0), (0, -1, 1)]);
    let column_major: Vec<_> = area
        .iter(VisitOrder::ColumnMajor)
        .map(|s| (s.x, s.y, s.z))
        .collect();
    assert_eq!(&column_major[..3], &[(0, -1, 0), (0, 0, 0), (0, -1, 1)]);
    assert_eq!(area.len(), 8);
    assert_eq!(section_major.len(), 8);

    let everything = SectionBox {
        min: SectionPos::new(i32::MIN, i32::MIN, i32::MIN),
        max: SectionPos::new(i32::MAX, i32::MAX, i32::MAX),
    };
    assert_eq!(everything.len(), u64::MAX);
    let inverted = SectionBox {
        min: SectionPos::new(1, 0, 0),
        max: SectionPos::new(0, 0, 0),
    };
    assert!(inverted.is_empty());
    assert_eq!(inverted.iter(VisitOrder::SectionMajor).count(), 0);
}

fn origin(at: SectionPos) -> BlockPos {
    BlockPos::new(at.x * 16, at.y * 16, at.z * 16)
}

fn numbered(bounds: BoundingBox) -> BoxVolume {
    let mut volume = BoxVolume::filled(bounds, BlockStateId::AIR).expect("small");
    let cells: Vec<BlockPos> = cells(&volume).into_iter().map(|(at, _)| at).collect();
    for (n, at) in cells.into_iter().enumerate() {
        let number = u16::try_from(n + 1).expect("few cells");
        let state = BlockStateId::checked(number, 10_000).expect("a listed state");
        volume.set_block(at, state).expect("inside");
    }
    volume
}

#[test]
fn a_box_section_reads_the_cells_the_box_reads_at_any_origin() {
    let corners = [
        BoundingBox {
            min: BlockPos::new(-20, -18, -33),
            max: BlockPos::new(3, 1, -15),
        },
        BoundingBox {
            min: BlockPos::new(i32::MAX - 20, i32::MAX - 17, i32::MAX - 5),
            max: BlockPos::new(i32::MAX, i32::MAX, i32::MAX),
        },
    ];
    for bounds in corners {
        let volume = numbered(bounds);
        let touched = SectionBox {
            min: SectionPos::from(bounds.min),
            max: SectionPos::from(bounds.max),
        };
        for at in touched.iter(VisitOrder::SectionMajor) {
            let section = volume.section(at).expect("touched");
            let base = origin(at);
            for local in LocalPos::all() {
                let pos = BlockPos::new(
                    base.x + i32::from(local.x()),
                    base.y + i32::from(local.y()),
                    base.z + i32::from(local.z()),
                );
                let expected = volume.block(pos).unwrap_or(BlockStateId::AIR);
                assert_eq!(section.get(local), expected, "{pos}");
            }
        }
    }
}

#[test]
fn a_cut_box_section_reads_default_and_drops_writes_past_the_box() {
    let bounds = BoundingBox {
        min: BlockPos::new(-2, 0, 5),
        max: BlockPos::new(1, 3, 6),
    };
    let mut volume = BoxVolume::filled(bounds, BlockStateId::AIR).expect("small");
    let at = SectionPos::new(-1, 0, 0);
    let mut section = volume.section_mut(at).expect("touched");
    section.fill(stone());
    assert_eq!(
        section.set(LocalPos::new(0, 0, 0), ore()),
        BlockStateId::AIR
    );
    assert_eq!(section.set(LocalPos::new(14, 0, 5), ore()), stone());

    let section = volume.section(at).expect("touched");
    let mut inside = 0;
    for local in LocalPos::all() {
        let pos = BlockPos::new(
            -16 + i32::from(local.x()),
            i32::from(local.y()),
            i32::from(local.z()),
        );
        let state = section.get(local);
        if volume.contains(pos) {
            inside += 1;
            let want = if (local.x(), local.y(), local.z()) == (14, 0, 5) {
                ore()
            } else {
                stone()
            };
            assert_eq!(state, want, "{pos}");
        } else {
            assert_eq!(state, BlockStateId::AIR, "{pos}");
        }
    }
    assert_eq!(inside, 2 * 4 * 2);
}
