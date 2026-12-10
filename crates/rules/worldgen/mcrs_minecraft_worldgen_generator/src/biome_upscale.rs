use crate::biome_window::BiomeWindow;
use mcrs_minecraft_biome::quart_pos::QuartPos;
use mcrs_minecraft_biome::zoom::{CellTerms, FiddleCache};
use mcrs_minecraft_chunk::VoxelPalette;
use mcrs_voxel::{BlockPos, SectionPos};
use std::ops::Range;

const EDGE: usize = SectionPos::SIZE;
const CELLS: usize = EDGE / QuartPos::SIZE + 1;
const SPAN: usize = CELLS + 1;

struct ColumnBiomes<'a> {
    grid: BiomeWindow<'a>,
    origin: QuartPos,
    first_row: i32,
    last_row: i32,
}

impl ColumnBiomes<'_> {
    fn at(&self, quart: QuartPos) -> u8 {
        let size = self.grid.volume().size();
        let x = quart.x - self.origin.x;
        let z = quart.z - self.origin.z;
        debug_assert!(
            (0..size.x).contains(&x) && (0..size.z).contains(&z),
            "quart {quart:?} lies outside the horizontal span of the grid"
        );
        let y = (quart.y.clamp(self.first_row, self.last_row) - self.origin.y).clamp(0, size.y - 1);
        self.grid.get(x, y, z)
    }

    fn neighbourhood(&self, quart_x: i32, quart_y: i32, quart_z: i32) -> Neighbourhood {
        let mut quarts = [[[0; SPAN]; SPAN]; SPAN];
        for (x, plane) in (quart_x - 1..).zip(&mut quarts) {
            for (y, row) in (quart_y - 1..).zip(plane) {
                for (z, biome) in (quart_z - 1..).zip(row) {
                    *biome = self.at(QuartPos::new(x, y, z));
                }
            }
        }
        Neighbourhood(quarts)
    }
}

struct Neighbourhood([[[u8; SPAN]; SPAN]; SPAN]);

impl Neighbourhood {
    fn single_biome(&self) -> Option<u8> {
        let quarts = self.0.as_flattened().as_flattened();
        let [first, ..] = *quarts else {
            return None;
        };
        quarts.iter().all(|&biome| biome == first).then_some(first)
    }

    fn most_common(&self) -> u8 {
        let mut tally = [0u16; 256];
        for &biome in self.0.as_flattened().as_flattened() {
            if let Some(count) = tally.get_mut(usize::from(biome)) {
                *count = count.saturating_add(1);
            }
        }
        let mut common = 0;
        let mut most = 0;
        for (biome, &count) in (0..=u8::MAX).zip(&tally) {
            if count > most {
                common = biome;
                most = count;
            }
        }
        common
    }

    fn corners(&self, x: usize, y: usize, z: usize) -> Option<[u8; 8]> {
        let corner =
            |dx: usize, dy: usize, dz: usize| self.0.get(x + dx)?.get(y + dy)?.get(z + dz).copied();
        Some([
            corner(0, 0, 0)?,
            corner(0, 0, 1)?,
            corner(0, 1, 0)?,
            corner(0, 1, 1)?,
            corner(1, 0, 0)?,
            corner(1, 0, 1)?,
            corner(1, 1, 0)?,
            corner(1, 1, 1)?,
        ])
    }
}

fn cell_span(cell: usize) -> Range<usize> {
    (cell * QuartPos::SIZE).saturating_sub(2)..(cell * QuartPos::SIZE + 2).min(EDGE)
}

#[inline]
fn fill_uniform(
    cells: &mut [u8],
    xs: &Range<usize>,
    ys: &Range<usize>,
    zs: &Range<usize>,
    biome: u8,
) {
    for y in ys.clone() {
        for z in zs.clone() {
            let row = (y * EDGE + z) * EDGE;
            if let Some(span) = cells.get_mut(row + xs.start..row + xs.end) {
                span.fill(biome);
            }
        }
    }
}

#[inline]
fn fill_nearest(
    cells: &mut [u8],
    terms: &CellTerms,
    corners: &[u8; 8],
    origin: BlockPos,
    xs: &Range<usize>,
    ys: Range<usize>,
    zs: &Range<usize>,
) {
    for y in ys {
        for z in zs.clone() {
            for x in xs.clone() {
                let pos = BlockPos::new(
                    origin.x + x as i32,
                    origin.y + y as i32,
                    origin.z + z as i32,
                );
                let nearest = terms.nearest(corners, pos);
                if let Some(cell) = cells.get_mut((y * EDGE + z) * EDGE + x) {
                    *cell = nearest;
                }
            }
        }
    }
}

pub fn upscale_biomes(
    grid: BiomeWindow<'_>,
    zoom_seed: i64,
    sections: &[i32],
    cache: &mut FiddleCache,
) -> Vec<VoxelPalette<u8, EDGE>> {
    let (Some(&first), Some(&last)) = (sections.first(), sections.last()) else {
        return Vec::new();
    };
    let min = grid.volume().min_block();
    let column = ColumnBiomes {
        grid,
        origin: QuartPos::of(min.into()),
        first_row: first * 4,
        last_row: last * 4 + 3,
    };
    let (block_x, block_z) = (min.x + 4, min.z + 4);

    cache.begin(
        zoom_seed,
        [
            (block_x - 2) >> 2,
            (first * 16 - 2) >> 2,
            (block_z - 2) >> 2,
        ],
        [6, (last - first + 1) * 4 + 2, 6],
    );

    sections
        .iter()
        .map(|&section_y| {
            let block_y = section_y * 16;
            let quarts = column.neighbourhood(block_x >> 2, section_y * 4, block_z >> 2);
            if let Some(biome) = quarts.single_biome() {
                return VoxelPalette::homogeneous(biome);
            }

            let common = quarts.most_common();
            let mut cube = Box::new([[[common; EDGE]; EDGE]; EDGE]);
            let cells = cube.as_flattened_mut().as_flattened_mut();
            for cell_y in 0..CELLS {
                for cell_z in 0..CELLS {
                    for cell_x in 0..CELLS {
                        let (xs, ys, zs) =
                            (cell_span(cell_x), cell_span(cell_y), cell_span(cell_z));
                        let Some(corners) = quarts.corners(cell_x, cell_y, cell_z) else {
                            continue;
                        };
                        let [first, ..] = corners;
                        let uniform = corners.iter().all(|&biome| biome == first);
                        if uniform && first != common {
                            fill_uniform(cells, &xs, &ys, &zs, first);
                        }
                        if uniform {
                            continue;
                        }
                        let terms = cache.cell_terms(BlockPos::new(
                            block_x + xs.start as i32,
                            block_y + ys.start as i32,
                            block_z + zs.start as i32,
                        ));
                        let origin = BlockPos::new(block_x, block_y, block_z);
                        fill_nearest(cells, &terms, &corners, origin, &xs, ys, &zs);
                    }
                }
            }
            VoxelPalette::from_cube(cube)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use glam::IVec3;
    use mcrs_minecraft_biome::quart_pos::QuartPos;
    use mcrs_minecraft_biome::zoom::{FiddleCache, obfuscate_seed, quart_cell};
    use mcrs_minecraft_chunk::{PalettedContainer, VoxelPalette};
    use mcrs_minecraft_noise::sample_grid::SampleGrid;
    use mcrs_voxel::BlockPos;

    use crate::biome_grid::BiomeGrid;
    use crate::biome_upscale::upscale_biomes;

    type Container = VoxelPalette<u8, 16>;

    fn grid_of(size: IVec3, min_block: IVec3, id: impl Fn(i32, i32, i32) -> u8) -> BiomeGrid {
        let volume = SampleGrid::new(size, min_block, IVec3::splat(4));
        let mut ids = vec![0u8; volume.len()];
        for x in 0..size.x {
            for y in 0..size.y {
                for z in 0..size.z {
                    ids[volume.index_unchecked(x, y, z)] = id(x, y, z);
                }
            }
        }
        BiomeGrid { volume, ids }
    }

    fn ringed_grid(sections: &[i32], id: impl Fn(i32, i32, i32) -> u8) -> BiomeGrid {
        let rows = sections.len() as i32 * 4 + 2;
        grid_of(
            IVec3::new(6, rows, 6),
            IVec3::new(48 - 4, sections[0] * 16 - 4, -32 - 4),
            id,
        )
    }

    fn assert_equals_plain_zoom(
        grid: &BiomeGrid,
        zoom_seed: i64,
        sections: &[i32],
        containers: &[Container],
        biome: impl Fn(QuartPos) -> u8,
    ) {
        let min = grid.volume.min_block();
        assert_eq!(containers.len(), sections.len());
        for (container, &section_y) in containers.iter().zip(sections) {
            for y in 0..16 {
                for z in 0..16 {
                    for x in 0..16 {
                        let pos = BlockPos::new(min.x + 4 + x, section_y * 16 + y, min.z + 4 + z);
                        assert_eq!(
                            container
                                .get_cell(x as usize, y as usize, z as usize)
                                .unwrap(),
                            biome(quart_cell(zoom_seed, pos)),
                            "block {x},{y},{z} of section {section_y}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_row_outside_the_column_is_answered_by_the_edge_row() {
        const MARGIN: u8 = 99;
        let sections = [-2, -1, 0, 1];
        let zoom_seed = obfuscate_seed(5);
        let grid = ringed_grid(&sections, |x, y, z| {
            if y == 0 || y == sections.len() as i32 * 4 + 1 {
                MARGIN
            } else {
                ((x + y + 2 * z) % 3) as u8
            }
        });
        let min = grid.volume.min_block();
        let rows = grid.volume.size().y;
        let read = |quart: QuartPos, low: i32, high: i32| {
            grid.get(
                quart.x - (min.x >> 2),
                (quart.y - (min.y >> 2)).clamp(low, high),
                quart.z - (min.z >> 2),
            )
        };

        let containers = upscale_biomes(
            grid.window(),
            zoom_seed,
            &sections,
            &mut FiddleCache::default(),
        );

        for container in &containers {
            container.for_each_distinct(|biome| assert_ne!(biome, MARGIN));
        }
        assert_equals_plain_zoom(&grid, zoom_seed, &sections, &containers, |quart| {
            read(quart, 1, rows - 2)
        });

        let reads_margin = (0..16).any(|y| {
            (0..16).any(|z| {
                (0..16).any(|x| {
                    let pos = BlockPos::new(min.x + 4 + x, sections[0] * 16 + y, min.z + 4 + z);
                    read(quart_cell(zoom_seed, pos), 0, rows - 1) == MARGIN
                })
            })
        });
        assert!(
            reads_margin,
            "the margin rows are never reached by the zoom"
        );
    }

    #[test]
    fn a_uniform_neighbourhood_gives_a_single_value_container() {
        let sections = [0, 1, 2];
        let zoom_seed = obfuscate_seed(5);
        let rows = sections.len() as i32 * 4 + 2;

        for margin in [5, 6] {
            let grid = ringed_grid(
                &sections,
                |_, y, _| {
                    if y == 0 || y == rows - 1 { margin } else { 5 }
                },
            );
            let containers = upscale_biomes(
                grid.window(),
                zoom_seed,
                &sections,
                &mut FiddleCache::default(),
            );
            assert_eq!(containers.len(), sections.len());
            for container in &containers {
                assert!(
                    matches!(container.0, PalettedContainer::Homogeneous(5)),
                    "margin {margin}"
                );
            }
        }
    }

    #[test]
    fn a_uniform_cell_is_filled_with_its_corner_biome() {
        let sections = [0, 1];
        let zoom_seed = obfuscate_seed(11);
        let grid = ringed_grid(&sections, |x, _, _| if x < 3 { 1 } else { 2 });
        let min = grid.volume.min_block();
        let rows = grid.volume.size().y;

        let containers = upscale_biomes(
            grid.window(),
            zoom_seed,
            &sections,
            &mut FiddleCache::default(),
        );

        for container in &containers {
            assert!(matches!(container.0, PalettedContainer::Heterogeneous(_)));
        }
        assert_equals_plain_zoom(&grid, zoom_seed, &sections, &containers, |quart| {
            grid.get(
                quart.x - (min.x >> 2),
                (quart.y - (min.y >> 2)).clamp(1, rows - 2),
                quart.z - (min.z >> 2),
            )
        });
    }

    #[test]
    fn a_single_row_grid_answers_every_height_from_that_row() {
        let sections = [-2, -1, 0, 1];
        let zoom_seed = obfuscate_seed(23);
        let grid = grid_of(
            IVec3::new(6, 1, 6),
            IVec3::new(48 - 4, 0, -32 - 4),
            |x, _, z| ((x + 2 * z) % 4) as u8,
        );
        let min = grid.volume.min_block();

        let containers = upscale_biomes(
            grid.window(),
            zoom_seed,
            &sections,
            &mut FiddleCache::default(),
        );

        for container in &containers {
            let mut distinct = 0;
            container.for_each_distinct(|_| distinct += 1);
            assert!(distinct > 1);
        }
        assert_equals_plain_zoom(&grid, zoom_seed, &sections, &containers, |quart| {
            grid.get(quart.x - (min.x >> 2), 0, quart.z - (min.z >> 2))
        });
    }
}
