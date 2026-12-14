use mcrs_minecraft_chunk::VoxelPalette;
use mcrs_minecraft_numeric::Divisor;
use mcrs_voxel::SectionPos;
use std::num::NonZeroU32;

type Container = VoxelPalette<u8, { SectionPos::SIZE }>;

const EDGE: i32 = SectionPos::SIZE as i32;
const EDGE_CELLS: Divisor<NonZeroU32> = Divisor::positive(EDGE).unwrap();

pub(crate) fn column_cell(first_section_y: i32, section_count: usize, y: i32) -> (usize, usize) {
    if section_count == 0 {
        return (0, 0);
    }
    let lowest = first_section_y * EDGE;
    let highest = (first_section_y + section_count as i32) * EDGE - 1;
    let above_lowest = y.clamp(lowest, highest).abs_diff(lowest) as usize;
    let edge = EDGE as usize;
    (above_lowest / edge, above_lowest % edge)
}

pub fn stored_biome(sections: &[Container], first_section_y: i32, x: i32, y: i32, z: i32) -> u8 {
    if sections.is_empty() {
        return 0;
    }
    let (section, local_y) = column_cell(first_section_y, sections.len(), y);
    sections
        .get(section)
        .and_then(|biomes| {
            biomes.get_cell(
                EDGE_CELLS.floor_mod(x) as usize,
                local_y,
                EDGE_CELLS.floor_mod(z) as usize,
            )
        })
        .unwrap_or(0)
}

pub fn stored_biomes_between(
    sections: &[Container],
    first_section_y: i32,
    lo: i32,
    hi: i32,
    out: &mut Vec<u16>,
) {
    out.clear();
    if sections.is_empty() {
        return;
    }
    let (lo, hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
    let (first, _) = column_cell(first_section_y, sections.len(), lo);
    let (last, _) = column_cell(first_section_y, sections.len(), hi);
    let between = sections.get(first..=last).unwrap_or_default();
    for section in between {
        section.for_each_distinct(|biome| {
            let biome = u16::from(biome);
            if !out.contains(&biome) {
                out.push(biome);
            }
        });
    }
}

pub fn present_biomes(sections: &[Container]) -> Vec<u16> {
    let mut present = Vec::new();
    for section in sections {
        section.for_each_distinct(|biome| present.push(u16::from(biome)));
    }
    present.sort_unstable();
    present.dedup();
    present
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_chunk::VoxelPalette;
    use mcrs_voxel::SectionPos;

    use crate::stored_biomes::{column_cell, present_biomes, stored_biome, stored_biomes_between};

    type Container = VoxelPalette<u8, { SectionPos::SIZE }>;

    #[test]
    fn a_height_outside_the_column_clamps_to_the_edge_layer() {
        assert_eq!(column_cell(-1, 3, -16), (0, 0));
        assert_eq!(column_cell(-1, 3, -1), (0, 15));
        assert_eq!(column_cell(-1, 3, 0), (1, 0));
        assert_eq!(column_cell(-1, 3, 21), (2, 5));
        assert_eq!(column_cell(-1, 3, 31), (2, 15));
        assert_eq!(column_cell(-1, 3, -5000), (0, 0));
        assert_eq!(column_cell(-1, 3, 5000), (2, 15));
        assert_eq!(column_cell(0, 0, 40), (0, 0));

        const BOTTOM: u8 = 7;
        const TOP: u8 = 9;
        let mut lowest = Container::homogeneous(1);
        lowest.fill_box(0, 16, 0, 1, 0, 16, BOTTOM);
        let mut middle = Container::homogeneous(3);
        middle.set_cell(15, 0, 15, 4);
        let mut highest = Container::homogeneous(2);
        highest.fill_box(0, 16, 15, 16, 0, 16, TOP);
        let sections = [lowest, middle, highest];

        assert_eq!(stored_biome(&sections, -1, 3, -16, 3), BOTTOM);
        assert_eq!(stored_biome(&sections, -1, 3, -15, 3), 1);
        assert_eq!(stored_biome(&sections, -1, 3, -17, 3), BOTTOM);
        assert_eq!(stored_biome(&sections, -1, 3, -4000, 3), BOTTOM);
        assert_eq!(stored_biome(&sections, -1, 3, 31, 3), TOP);
        assert_eq!(stored_biome(&sections, -1, 3, 30, 3), 2);
        assert_eq!(stored_biome(&sections, -1, 3, 32, 3), TOP);
        assert_eq!(stored_biome(&sections, -1, 3, 4000, 3), TOP);
        assert_eq!(stored_biome(&sections, -1, -1, 0, -1), 4);
        assert_eq!(stored_biome(&[], 0, 0, 0, 0), 0);
    }

    #[test]
    fn the_biomes_between_two_heights_clear_what_the_buffer_held() {
        let sections = [Container::homogeneous(4)];
        let mut out = vec![99, 98];
        stored_biomes_between(&sections, 0, 3, 3, &mut out);
        assert_eq!(out, [4]);
        stored_biomes_between(&[], 0, 3, 3, &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn the_present_biomes_are_every_distinct_value_in_ascending_order() {
        let mut mixed = Container::homogeneous(9);
        mixed.set_cell(1, 1, 1, 2);
        mixed.set_cell(2, 2, 2, 7);
        let mut other = Container::homogeneous(7);
        other.set_cell(0, 0, 0, 2);
        other.set_cell(3, 3, 3, 30);
        let sections = [mixed, Container::homogeneous(2), other];

        assert_eq!(present_biomes(&sections), [2, 7, 9, 30]);
        assert_eq!(present_biomes(&[Container::homogeneous(5)]), [5]);
        assert!(present_biomes(&[]).is_empty());
    }
}
