use mcrs_minecraft_chunk::VoxelPalette;
use mcrs_voxel::SectionPos;

type Container = VoxelPalette<u8, { SectionPos::SIZE }>;

const EDGE: i32 = SectionPos::SIZE as i32;

pub fn column_cell(first_section_y: i32, section_count: usize, y: i32) -> (usize, usize) {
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
                x.rem_euclid(EDGE) as usize,
                local_y,
                z.rem_euclid(EDGE) as usize,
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
    use mcrs_minecraft_biome::parameter_list::Preset;
    use mcrs_minecraft_biome::zoom::{FiddleCache, obfuscate_seed, quart_cell};
    use mcrs_minecraft_chunk::VoxelPalette;
    use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::{
        preset_ids, registry_numbered_as,
    };
    use mcrs_minecraft_worldgen_generator_fixtures::support::biomes_of;
    use mcrs_minecraft_worldgen_seed_map::MultiNoiseBiomeTable;
    use mcrs_voxel::{BlockPos, SectionPos};

    use crate::biome_grid::BiomeGrid;
    use crate::biome_upscale::upscale_biomes;
    use crate::multi_noise_grid;
    use crate::stored_biomes::{column_cell, present_biomes, stored_biome, stored_biomes_between};
    use mcrs_minecraft_worldgen_generator_fixtures::support::build_settings_router;

    type Container = VoxelPalette<u8, { SectionPos::SIZE }>;

    struct RealColumn {
        block_x: i32,
        sections: Vec<i32>,
        zoom_seed: i64,
        grid: BiomeGrid,
        containers: Vec<Container>,
    }

    fn real_column() -> RealColumn {
        let router = build_settings_router("overworld", 2).router;
        let ids = preset_ids();
        let table = MultiNoiseBiomeTable::of_preset(
            Preset::Overworld,
            biomes_of(&registry_numbered_as(&ids)),
        )
        .expect("the overworld preset resolves");
        let sections: Vec<i32> = (-4..20).collect();
        let zoom_seed = obfuscate_seed(2);

        for chunk_x in 0..64 {
            let block_x = chunk_x * 16;
            let grid = multi_noise_grid(&router, &table, None, block_x, 0, &sections)
                .expect("the multi-noise path builds a grid");
            let containers = upscale_biomes(
                grid.window(),
                zoom_seed,
                &sections,
                &mut FiddleCache::default(),
            );
            let mixed = containers.iter().any(|container| {
                let mut distinct = 0;
                container.for_each_distinct(|_| distinct += 1);
                distinct > 1
            });
            if mixed {
                return RealColumn {
                    block_x,
                    sections,
                    zoom_seed,
                    grid,
                    containers,
                };
            }
        }
        panic!("no column with a section of several biomes");
    }

    #[test]
    fn the_stored_read_equals_the_clamped_zoom_at_every_block() {
        let column = real_column();
        let first = column.sections[0];
        let min = column.grid.volume.min_block();
        let rows = column.grid.volume.size().y;
        let expected = |pos: BlockPos| {
            let quart = quart_cell(column.zoom_seed, pos);
            column.grid.get(
                quart.x - (min.x >> 2),
                (quart.y - (min.y >> 2)).clamp(0, rows - 1),
                quart.z - (min.z >> 2),
            )
        };

        let lowest = first * 16;
        let highest = (first + column.sections.len() as i32) * 16 - 1;
        for y in lowest..=highest {
            for z in 0..16 {
                for x in 0..16 {
                    let pos = BlockPos::new(column.block_x + x, y, z);
                    assert_eq!(
                        stored_biome(&column.containers, first, pos.x, pos.y, pos.z),
                        expected(pos),
                        "block {x},{y},{z} of the column at x {}",
                        column.block_x
                    );
                }
            }
        }
    }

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
    fn the_biomes_between_two_heights_hold_every_biome_read_between_them() {
        let column = real_column();
        let first = column.sections[0];
        let lowest = first * 16;
        let highest = (first + column.sections.len() as i32) * 16 - 1;
        let strips = [(0, 0), (15, 0), (0, 15), (15, 15), (8, 8)];
        let ranges = [
            (0, 5),
            (100, 20),
            (10, 20),
            (15, 16),
            (lowest, highest),
            (lowest - 100, lowest - 50),
            (lowest - 100, 0),
            (300, highest + 400),
            (-5000, 5000),
        ];

        let mut out = Vec::new();
        for (lo, hi) in ranges {
            stored_biomes_between(&column.containers, first, lo, hi, &mut out);

            let (lo, hi) = (
                lo.min(hi).clamp(lowest, highest),
                lo.max(hi).clamp(lowest, highest),
            );
            for (x, z) in strips {
                for y in lo..=hi {
                    let biome = u16::from(stored_biome(
                        &column.containers,
                        first,
                        column.block_x + x,
                        y,
                        z,
                    ));
                    assert!(
                        out.contains(&biome),
                        "biome {biome} at {x},{y},{z} for {lo}..{hi}"
                    );
                }
            }

            let mut covered = Vec::new();
            for y in lo..=hi {
                let (section, _) = column_cell(first, column.containers.len(), y);
                column.containers[section]
                    .for_each_distinct(|biome| covered.push(u16::from(biome)));
            }
            for biome in &out {
                assert!(
                    covered.contains(biome),
                    "biome {biome} is in no covered section for {lo}..{hi}"
                );
            }
            let mut distinct = out.clone();
            distinct.sort_unstable();
            distinct.dedup();
            assert_eq!(distinct.len(), out.len(), "a value repeats for {lo}..{hi}");
        }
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
