use mcrs_minecraft_chunk::SectionStates;
use mcrs_minecraft_volume::{
    BlockVolume, BlockVolumeMut, BoxVolume, PaletteBuffer, SectionBlocks, SectionBlocksMut,
};
use mcrs_minecraft_volume_paletted::{PalettedSection, PalettedSectionMut};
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
    let mut states = SectionStates::Homogeneous(BlockStateId::AIR);
    let mut section = PalettedSectionMut(&mut states);
    section.fill_box(LocalPos::new(0, 0, 0), LocalPos::new(15, 3, 15), stone());
    section.fill_box(LocalPos::new(2, 1, 2), LocalPos::new(3, 2, 3), ore());
    assert_eq!(
        section.set(LocalPos::new(15, 15, 15), ore()),
        BlockStateId::AIR
    );

    let section = PalettedSection(&states);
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

    let mut cells = [BlockStateId::checked(3, 4).expect("a listed state"); LocalPos::COUNT];
    section.copy_to(&mut cells);
    for at in LocalPos::all() {
        assert_eq!(cells[at.index()], section.get(at), "{at:?}");
    }
    assert_eq!(cells[LocalPos::new(2, 2, 3).index()], ore());

    PalettedSectionMut(&mut states).fill(stone());
    assert_eq!(PalettedSection(&states).uniform(), Some(stone()));
}

#[test]
fn a_dense_section_builds_the_palette_its_paletted_twin_keeps() {
    let bounds = BoundingBox {
        min: BlockPos::new(0, 0, 0),
        max: BlockPos::new(15, 15, 15),
    };
    let mut dense = BoxVolume::filled(bounds, BlockStateId::AIR).expect("one section");
    let mut paletted = SectionStates::Homogeneous(BlockStateId::AIR);
    for (i, pos) in [
        BlockPos::new(1, 2, 3),
        BlockPos::new(4, 5, 6),
        BlockPos::new(7, 8, 9),
        BlockPos::new(1, 1, 1),
    ]
    .into_iter()
    .enumerate()
    {
        let state =
            BlockStateId::checked(if i % 2 == 0 { 3 } else { 4 }, 5).expect("a listed state");
        dense.set_block(pos, state).expect("inside");
        PalettedSectionMut(&mut paletted).set(LocalPos::from(pos), state);
    }

    let mut buffer = PaletteBuffer::default();
    let dense_section = dense.section(SectionPos::new(0, 0, 0)).expect("inside");
    let built = sorted(dense_section.palette(&mut buffer).iter());
    let mut unused = PaletteBuffer::default();
    let paletted_section = PalettedSection(&paletted);
    let kept = sorted(paletted_section.palette(&mut unused).iter());
    assert_eq!(built, kept);
    assert_eq!(dense_section.uniform(), None);
}
