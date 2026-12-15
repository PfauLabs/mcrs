use crate::biome_window::BiomeWindow;
use crate::climate_box::{BiomeBuffers, ClimateBox, QUART_STEP};
use core::num::NonZeroUsize;
use glam::IVec3;
use mcrs_minecraft_biome::quart_pos::QuartPos;
use mcrs_minecraft_biome::source::{BetaLandBiome, BiomeSource, beta_biome_from_climate};
use mcrs_minecraft_biome::zoom::{CellTerms, FiddleCache, obfuscate_seed};
use mcrs_minecraft_chunk::VoxelPalette;
use mcrs_minecraft_chunk::voxel_palette::BiomePalette;
use mcrs_minecraft_noise::sample_grid::GridStep;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_resource_id::NarrowError;
use mcrs_minecraft_worldgen_density_function::{EROSION, TEMPERATURE, VEGETATION};
use mcrs_minecraft_worldgen_density_router::NoiseRouter;
use mcrs_minecraft_worldgen_key::registry_keys::BIOME;
use mcrs_minecraft_worldgen_seed_map::{EndBiomes, MultiNoiseBiomeTable, is_central_end_chunk};
use mcrs_voxel::{BlockPos, ColumnPos, SectionPos};
use std::ops::Range;
use std::sync::Arc;

#[derive(Clone, Default)]
pub enum ColumnBiomes {
    #[default]
    None,
    MultiNoise(Arc<MultiNoiseBiomeTable>),
    Fixed(u8),
    Beta(BetaBiomes),
    TheEnd(EndBiomes<u8>),
}

#[derive(Clone)]
pub struct BetaBiomes {
    land: [u8; 11],
    lookup: Arc<[[BetaLandBiome; 64]; 64]>,
}

impl BetaBiomes {
    #[inline]
    pub fn biome_at(&self, temperature: f32, rain: f32) -> u8 {
        let biome = beta_biome_from_climate(&self.lookup, temperature, rain);
        self.land.get(biome as usize).copied().unwrap_or_default()
    }
}

impl ColumnBiomes {
    pub fn new(
        source: Option<&BiomeSource>,
        multi_noise: Option<Arc<MultiNoiseBiomeTable>>,
        end: Option<EndBiomes>,
    ) -> Result<Self, NarrowError> {
        Ok(match source {
            Some(BiomeSource::MultiNoise(_)) => multi_noise.map_or(Self::None, Self::MultiNoise),
            Some(BiomeSource::Fixed { biome }) => Self::Fixed(biome.narrow()?),
            Some(BiomeSource::Beta {
                land_biomes,
                lookup,
            }) => {
                let mut land = [0; 11];
                for (stored, biome) in land.iter_mut().zip(land_biomes) {
                    *stored = biome.narrow()?;
                }
                Self::Beta(BetaBiomes {
                    land,
                    lookup: Arc::clone(lookup),
                })
            }
            Some(BiomeSource::TheEnd) => match end {
                Some(end) => Self::TheEnd(end.try_map(narrow_biome_number)?),
                None => Self::None,
            },
            _ => Self::None,
        })
    }
}

fn narrow_biome_number(number: u16) -> Result<u8, NarrowError> {
    u8::try_from(number).map_err(|_| NarrowError {
        registry: BIOME.location().to_string(),
        id: number,
        bits: u8::BITS,
    })
}

pub(crate) fn column_biome_palettes(
    noise_router: &NoiseRouter,
    biomes: &ColumnBiomes,
    climate: Option<&ClimateBox>,
    col: ColumnPos,
    y_sections: &[i32],
    fiddle: &mut FiddleCache,
    buffers: &mut BiomeBuffers,
) -> (Vec<BiomePalette>, bool) {
    let (block_x, block_z) = (col.x * 16, col.z * 16);
    match biomes {
        ColumnBiomes::MultiNoise(table) => {
            let palettes = multi_noise_palettes(
                noise_router,
                table,
                climate,
                col,
                y_sections,
                fiddle,
                buffers,
            );
            (palettes, true)
        }
        ColumnBiomes::Fixed(biome) => (
            vec![BiomePalette::homogeneous(*biome); y_sections.len()],
            true,
        ),
        ColumnBiomes::Beta(beta) => {
            let grid = beta_biome_grid(noise_router, beta, block_x, block_z, buffers);
            (
                upscale_column(grid, noise_router, y_sections, fiddle),
                false,
            )
        }
        ColumnBiomes::TheEnd(end) => {
            let palettes = end_biome_grid(noise_router, end, block_x, block_z, y_sections, buffers)
                .map_or_else(Vec::new, |grid| {
                    upscale_column(grid, noise_router, y_sections, fiddle)
                });
            (palettes, true)
        }
        ColumnBiomes::None => (vec![BiomePalette::default(); y_sections.len()], false),
    }
}

fn upscale_column(
    grid: BiomeWindow<'_>,
    noise_router: &NoiseRouter,
    y_sections: &[i32],
    fiddle: &mut FiddleCache,
) -> Vec<BiomePalette> {
    let zoom_seed = obfuscate_seed(noise_router.world_seed as i64);
    upscale_biomes(grid, zoom_seed, y_sections, fiddle)
}

pub fn multi_noise_palettes(
    noise_router: &NoiseRouter,
    table: &MultiNoiseBiomeTable,
    climate: Option<&ClimateBox>,
    col: ColumnPos,
    y_sections: &[i32],
    fiddle: &mut FiddleCache,
    buffers: &mut BiomeBuffers,
) -> Vec<BiomePalette> {
    let upscale =
        |window: BiomeWindow<'_>| upscale_column(window, noise_router, y_sections, fiddle);
    with_column_window(
        noise_router,
        table,
        climate,
        col,
        y_sections,
        buffers,
        upscale,
    )
    .unwrap_or_default()
}

pub fn multi_noise_grid(
    noise_router: &NoiseRouter,
    table: &MultiNoiseBiomeTable,
    climate: Option<&ClimateBox>,
    col: ColumnPos,
    y_sections: &[i32],
    buffers: &mut BiomeBuffers,
) -> Option<BiomeGrid> {
    let copy = BiomeGrid::from_window;
    with_column_window(noise_router, table, climate, col, y_sections, buffers, copy)
}

fn with_column_window<R>(
    noise_router: &NoiseRouter,
    table: &MultiNoiseBiomeTable,
    climate: Option<&ClimateBox>,
    col: ColumnPos,
    y_sections: &[i32],
    buffers: &mut BiomeBuffers,
    lend: impl FnOnce(BiomeWindow<'_>) -> R,
) -> Option<R> {
    let (&first, &last) = (y_sections.first()?, y_sections.last()?);
    let spans_sections = |window: &BiomeWindow<'_>| {
        let volume = window.volume();
        volume.min_block().y == first * 16 && volume.size().y == (last - first + 1) * 4
    };
    let shared = climate.and_then(|climate| climate.window(col));
    if let Some(window) = shared.filter(spans_sections) {
        return Some(lend(window));
    }
    let BiomeBuffers { climate, alone, .. } = buffers;
    alone.resample(noise_router, table, [col], y_sections, climate)?;
    Some(lend(alone.window(col)?))
}

pub fn beta_biome_grid<'b>(
    noise_router: &NoiseRouter,
    beta: &BetaBiomes,
    block_x: i32,
    block_z: i32,
    buffers: &'b mut BiomeBuffers,
) -> BiomeWindow<'b> {
    let volume = SampleGrid::new(
        IVec3::new(6, 1, 6),
        IVec3::new(block_x - 4, 0, block_z - 4),
        QUART_COLUMN_STEP,
    );
    let points = volume.len();
    let BiomeBuffers {
        climate,
        beta_climate,
        ids,
        ..
    } = buffers;
    beta_climate.clear();
    beta_climate.resize(2 * points, 0.0);
    noise_router.fill_roots(
        &mut climate.ws,
        &volume,
        &[TEMPERATURE, VEGETATION],
        beta_climate,
    );
    let (temperatures, rains) = beta_climate.split_at_checked(points).unwrap_or_default();
    ids.clear();
    ids.extend(
        (temperatures.iter().zip(rains))
            .map(|(&temperature, &rain)| beta.biome_at(temperature, rain)),
    );
    BiomeWindow::new(volume, volume, 0, 0, ids)
}

pub struct BiomeGrid {
    pub volume: SampleGrid,
    pub ids: Vec<u8>,
}

impl BiomeGrid {
    #[must_use]
    pub fn from_window(window: BiomeWindow<'_>) -> Self {
        let volume = window.volume();
        let size = volume.size();
        let mut ids = Vec::with_capacity(volume.len());
        for z in 0..size.z {
            for x in 0..size.x {
                for y in 0..size.y {
                    ids.push(window.get(x, y, z));
                }
            }
        }
        Self { volume, ids }
    }

    #[inline]
    pub fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        let index = self.volume.index_unchecked(x, y, z);
        self.ids.get(index).copied().unwrap_or_default()
    }

    #[must_use]
    pub fn window(&self) -> BiomeWindow<'_> {
        BiomeWindow::new(self.volume, self.volume, 0, 0, &self.ids)
    }
}

fn end_biome_grid<'b>(
    noise_router: &NoiseRouter,
    end: &EndBiomes<u8>,
    block_x: i32,
    block_z: i32,
    y_sections: &[i32],
    buffers: &'b mut BiomeBuffers,
) -> Option<BiomeWindow<'b>> {
    let (&first, &last) = (y_sections.first()?, y_sections.last()?);
    let rows = (last - first + 1) * 4;
    let row_count = usize::try_from(rows).ok().and_then(NonZeroUsize::new)?;
    let volume = SampleGrid::new(
        IVec3::new(6, rows, 6),
        IVec3::new(block_x - 4, first * 16, block_z - 4),
        QUART_STEP,
    );
    let BiomeBuffers {
        climate,
        erosion,
        ids,
        ..
    } = buffers;
    ids.clear();
    let (chunk_x, chunk_z) = (block_x >> 4, block_z >> 4);
    let mut ring = (-1..=1).flat_map(|dz| (-1..=1).map(move |dx| (chunk_x + dx, chunk_z + dz)));
    if ring.all(|(x, z)| is_central_end_chunk(x, z)) {
        ids.resize(volume.len(), end.end);
        return Some(BiomeWindow::new(volume, volume, 0, 0, ids));
    }
    let centres = SampleGrid::new(
        IVec3::new(3, rows, 3),
        IVec3::new(chunk_x * 16 - 8, first * 16, chunk_z * 16 - 8),
        EROSION_CENTRE_STEP,
    );
    erosion.clear();
    erosion.resize(centres.len(), 0.0);
    noise_router.fill_roots(&mut climate.ws, &centres, &[EROSION], erosion);

    for z in 0..6 {
        for x in 0..6 {
            let quart_chunk_x = volume.block_x(x) >> 4;
            let quart_chunk_z = volume.block_z(z) >> 4;
            let centre = (quart_chunk_x - chunk_x + 1) + (quart_chunk_z - chunk_z + 1) * 3;
            let start = usize::try_from(centre).ok()?.checked_mul(row_count.get())?;
            let column = erosion.get(start..start.checked_add(row_count.get())?)?;
            ids.extend(
                column
                    .iter()
                    .map(|&erosion| end.pick(quart_chunk_x, quart_chunk_z, || f64::from(erosion))),
            );
        }
    }
    Some(BiomeWindow::new(volume, volume, 0, 0, ids))
}

const QUART_COLUMN_STEP: GridStep = GridStep::of(IVec3::new(4, 1, 4)).unwrap();
const EROSION_CENTRE_STEP: GridStep = GridStep::of(IVec3::new(16, 4, 16)).unwrap();
const EDGE: usize = SectionPos::SIZE;
const CELLS: usize = EDGE / QuartPos::SIZE + 1;
const SPAN: usize = CELLS + 1;

struct UpscaleColumn<'a> {
    grid: BiomeWindow<'a>,
    origin: QuartPos,
    first_row: i32,
    last_row: i32,
}

impl UpscaleColumn<'_> {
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
    let column = UpscaleColumn {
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
    use crate::climate_box::BiomeBuffers;
    use crate::column_biomes::{
        BiomeGrid, ColumnBiomes, column_biome_palettes, end_biome_grid, multi_noise_grid,
        upscale_biomes,
    };
    use glam::IVec3;
    use mcrs_minecraft_biome::parameter_list::Preset;
    use mcrs_minecraft_biome::quart_pos::QuartPos;
    use mcrs_minecraft_biome::source::BiomeSource;
    use mcrs_minecraft_biome::zoom::{FiddleCache, obfuscate_seed, quart_cell};
    use mcrs_minecraft_chunk::{PalettedContainer, VoxelPalette};
    use mcrs_minecraft_heightmap::heightmap_predicates;
    use mcrs_minecraft_noise::sample_grid::GridStep;
    use mcrs_minecraft_noise::sample_grid::SampleGrid;
    use mcrs_minecraft_registry_fixtures::biomes_of;
    use mcrs_minecraft_registry_fixtures::{block_tags, blocks, preset_ids, registry_numbered_as};
    use mcrs_minecraft_worldgen_corpus_fixtures::support::build_settings_router;
    use mcrs_minecraft_worldgen_density_router::NoiseTerrain;
    use mcrs_minecraft_worldgen_seed_map::{
        BiomeLookup, EndBiomes, IndexInputs, MultiNoiseBiomeTable, StructureIndex,
    };
    use mcrs_minecraft_worldgen_staging::{stored_biome, stored_biomes_between};
    use mcrs_minecraft_worldgen_structure::frozen::DimensionStructureTables;
    use mcrs_voxel::{BlockPos, ColumnPos};
    use std::collections::BTreeSet;
    use std::sync::{Arc, LazyLock};

    use crate::terrain_plan::dimension_y_sections;

    type Container = VoxelPalette<u8, 16>;

    fn grid_of(size: IVec3, min_block: IVec3, id: impl Fn(i32, i32, i32) -> u8) -> BiomeGrid {
        let volume = SampleGrid::new(size, min_block, GridStep::of(IVec3::splat(4)).unwrap());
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

    const IDS: EndBiomes = EndBiomes {
        end: 1,
        highlands: 2,
        midlands: 3,
        islands: 4,
        barrens: 5,
    };

    static TERRAIN: LazyLock<Arc<NoiseTerrain>> =
        LazyLock::new(|| Arc::new(build_settings_router("end", 7).unwrap()));

    fn end_index() -> StructureIndex {
        StructureIndex::new(IndexInputs {
            tables: Arc::new(DimensionStructureTables {
                frozen: Arc::default(),
                live: Vec::new(),
            }),
            seed: 7,
            terrain: Arc::clone(&TERRAIN),
            biomes: BiomeLookup::TheEnd(IDS),
            predicates: heightmap_predicates(blocks(), block_tags().unwrap()),
            world: Arc::default(),
            climate: Arc::from([]),
            accessor_min_y: 0,
            accessor_height: 256,
        })
        .expect("empty tables place no set at the origin")
    }

    fn chunk_on_a_biome_edge(biome: &mut impl FnMut(IVec3) -> Option<u16>) -> (i32, i32) {
        let mut pick = |x: i32, z: i32| biome(IVec3::new(x * 16, 0, z * 16));
        (100..2000)
            .map(|chunk_x| (chunk_x, 37))
            .find(|&(x, z)| {
                [(-1, 0), (-1, 1), (0, 1)]
                    .into_iter()
                    .any(|(dx, dz)| pick(x + dx, z + dz) != pick(x + dz, z + dx))
            })
            .expect("the outer end has biome edges")
    }

    #[test]
    fn every_quart_of_an_end_column_takes_the_biome_the_structures_pick() {
        let narrowed = IDS.try_map(u8::try_from).unwrap();
        let router = &TERRAIN.router;
        let y_sections = dimension_y_sections(router, 0, 16);
        let index = end_index();
        let mut biome = index.noise_biomes();
        let edge = chunk_on_a_biome_edge(&mut biome);
        let mut buffers = BiomeBuffers::default();
        for (chunk_x, chunk_z) in [(0, 0), (64, 0), (0, -65), edge] {
            let grid = end_biome_grid(
                router,
                &narrowed,
                chunk_x * 16,
                chunk_z * 16,
                &y_sections,
                &mut buffers,
            )
            .expect("an end column has rows");
            let size = grid.volume().size();
            for z in 0..size.z {
                for x in 0..size.x {
                    for y in 0..size.y {
                        let block = IVec3::new(
                            grid.volume().block_x(x),
                            grid.volume().block_y(y),
                            grid.volume().block_z(z),
                        );
                        assert_eq!(
                            Some(u16::from(grid.get(x, y, z))),
                            biome(block),
                            "chunk {chunk_x},{chunk_z}, block {block}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn an_end_column_near_the_origin_stores_the_end_alone() {
        let biomes = ColumnBiomes::new(Some(&BiomeSource::TheEnd), None, Some(IDS)).unwrap();
        let y_sections = dimension_y_sections(&TERRAIN.router, 0, 16);
        let (palettes, _) = column_biome_palettes(
            &TERRAIN.router,
            &biomes,
            None,
            ColumnPos::new(0, 0),
            &y_sections,
            &mut FiddleCache::default(),
            &mut BiomeBuffers::default(),
        );
        let mut stored = BTreeSet::new();
        for palette in &palettes {
            palette.for_each_distinct(|biome| {
                stored.insert(biome);
            });
        }
        assert_eq!(stored, BTreeSet::from([1]));
    }

    struct RealColumn {
        block_x: i32,
        sections: Vec<i32>,
        zoom_seed: i64,
        grid: BiomeGrid,
        containers: Vec<Container>,
    }

    fn real_column() -> RealColumn {
        let router = build_settings_router("overworld", 2).unwrap().router;
        let ids = preset_ids();
        let table = MultiNoiseBiomeTable::of_preset(
            Preset::Overworld,
            biomes_of(&registry_numbered_as(&ids).unwrap()).unwrap(),
        )
        .expect("the overworld preset resolves");
        let sections: Vec<i32> = (-4..20).collect();
        let zoom_seed = obfuscate_seed(2);

        for chunk_x in 0..64 {
            let block_x = chunk_x * 16;
            let grid = multi_noise_grid(
                &router,
                &table,
                None,
                ColumnPos::new(chunk_x, 0),
                &sections,
                &mut BiomeBuffers::default(),
            )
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
                let section = ((y - lowest) / 16) as usize;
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
}
