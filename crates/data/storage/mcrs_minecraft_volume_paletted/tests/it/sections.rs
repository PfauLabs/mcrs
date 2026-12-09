use mcrs_minecraft_volume::{
    BlockVolume, BlockVolumeMut, BoxVolume, PaletteBuffer, SectionBlocks, SectionBlocksMut,
};
use mcrs_minecraft_volume_paletted::SparseVolume;
use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox, LocalPos, SectionPos};

fn stone() -> BlockStateId {
    BlockStateId::checked(1, 3).expect("a listed state")
}

fn ore() -> BlockStateId {
    BlockStateId::checked(2, 3).expect("a listed state")
}

fn sorted<I>(palette: I) -> Vec<(BlockStateId, u16)>
where
    I: Iterator<Item = (BlockStateId, u16)>,
{
    let mut entries: Vec<_> = palette.collect();
    entries.sort();
    entries
}

#[test]
fn a_paletted_section_fills_inclusive_boxes_and_counts_its_palette() {
    let at = SectionPos::new(0, 0, 0);
    let mut volume = SparseVolume::unbounded();
    volume.insert(at, BlockStateId::AIR);
    let mut section = volume.section_mut(at).expect("present");
    section.fill_box(LocalPos::new(0, 0, 0), LocalPos::new(15, 3, 15), stone());
    section.fill_box(LocalPos::new(2, 1, 2), LocalPos::new(3, 2, 3), ore());
    assert_eq!(
        section.set(LocalPos::new(15, 15, 15), ore()),
        BlockStateId::AIR
    );

    let section = volume.section(at).expect("present");
    assert_eq!(section.uniform(), None);
    let mut buffer = PaletteBuffer::default();
    let palette = section.palette(&mut buffer);
    assert_eq!(
        sorted(palette.iter()),
        vec![
            (BlockStateId::AIR, 4096 - 1024 - 1),
            (stone(), 1024 - 8),
            (ore(), 9)
        ]
    );
    assert!(palette.any(|state| state == ore()));
    assert_eq!(palette.count(|state| state != BlockStateId::AIR), 1024 + 1);

    let mut cells = [BlockStateId::checked(3, 4).expect("a listed state"); SectionPos::VOLUME];
    section.copy_to(&mut cells);
    for at in LocalPos::all() {
        assert_eq!(cells[at.index()], section.get(at), "{at:?}");
    }
    assert_eq!(cells[LocalPos::new(2, 2, 3).index()], ore());

    volume.section_mut(at).expect("present").fill(stone());
    assert_eq!(
        volume.section(at).expect("present").uniform(),
        Some(stone())
    );
}

#[test]
fn a_dense_section_builds_the_palette_its_paletted_twin_keeps() {
    let bounds = BoundingBox {
        min: BlockPos::new(0, 0, 0),
        max: BlockPos::new(15, 15, 15),
    };
    let mut dense = BoxVolume::filled(bounds, BlockStateId::AIR).expect("one section");
    let mut paletted = SparseVolume::unbounded();
    let at = SectionPos::new(0, 0, 0);
    paletted.insert(at, BlockStateId::AIR);
    for (i, pos) in [(1, 2, 3), (4, 5, 6), (7, 8, 9), (1, 1, 1)]
        .into_iter()
        .enumerate()
    {
        let state =
            BlockStateId::checked(if i % 2 == 0 { 3 } else { 4 }, 5).expect("a listed state");
        let pos = BlockPos::from(pos);
        dense.set_block(pos, state).expect("inside");
        paletted.set_block(pos, state).expect("present");
    }

    let mut buffer = PaletteBuffer::default();
    let dense_section = dense.section(at).expect("inside");
    let built = sorted(dense_section.palette(&mut buffer).iter());
    let mut unused = PaletteBuffer::default();
    let paletted_section = paletted.section(at).expect("present");
    let kept = sorted(paletted_section.palette(&mut unused).iter());
    assert_eq!(built, kept);
    assert_eq!(dense_section.uniform(), None);
}
