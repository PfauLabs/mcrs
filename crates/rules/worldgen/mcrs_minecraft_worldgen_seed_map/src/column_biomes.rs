use crate::biome_window::BiomeWindow;
use crate::climate_box::{BiomeBuffers, ClimateBox, ClimateSampleError, QUART_STEP};
use crate::end_biomes::{EndBiomes, is_central_end_chunk};
use crate::multi_noise_biomes::{BiomeTableError, MultiNoiseBiomeTable, climate_target_at};
use core::num::NonZeroUsize;
use glam::IVec3;
use mcrs_minecraft_biome::quart_pos::QuartPos;
use mcrs_minecraft_biome::source::{
    BetaLandBiome, BiomeSource, MultiNoiseBiomeSource, beta_biome_from_climate,
};
use mcrs_minecraft_biome::zoom::{CellTerms, FiddleCache, obfuscate_seed, upscale_at};
use mcrs_minecraft_chunk::VoxelPalette;
use mcrs_minecraft_chunk::voxel_palette::BiomePalette;
use mcrs_minecraft_noise::sample_grid::GridStep;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_resource_id::{Id, NarrowError};
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_function::{EROSION, TEMPERATURE, VEGETATION};
use mcrs_minecraft_worldgen_density_router::NoiseRouter;
use mcrs_minecraft_worldgen_key::registry_keys::{BIOME, Biome};
use mcrs_voxel::{BlockPos, ColumnPos, SectionPos};
use std::ops::Range;
use std::sync::Arc;

#[derive(Clone)]
pub enum ColumnBiomes {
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
    pub fn new(
        land_biomes: &[Id<Biome>; 11],
        lookup: &Arc<[[BetaLandBiome; 64]; 64]>,
    ) -> Result<Self, NarrowError> {
        let mut land = [0; 11];
        for (stored, biome) in land.iter_mut().zip(land_biomes) {
            *stored = biome.narrow()?;
        }
        Ok(BetaBiomes {
            land,
            lookup: Arc::clone(lookup),
        })
    }

    #[must_use]
    pub fn land(&self) -> [u8; 11] {
        self.land
    }

    #[inline]
    #[must_use]
    pub fn land_at(&self, temperature: f32, rain: f32) -> BetaLandBiome {
        beta_biome_from_climate(&self.lookup, temperature, rain)
    }

    #[inline]
    pub fn biome_at(&self, temperature: f32, rain: f32) -> u8 {
        let [
            ice_desert,
            tundra,
            savanna,
            desert,
            swampland,
            taiga,
            shrubland,
            forest,
            plains,
            seasonal_forest,
            rainforest,
        ] = self.land;
        match self.land_at(temperature, rain) {
            BetaLandBiome::IceDesert => ice_desert,
            BetaLandBiome::Tundra => tundra,
            BetaLandBiome::Savanna => savanna,
            BetaLandBiome::Desert => desert,
            BetaLandBiome::Swampland => swampland,
            BetaLandBiome::Taiga => taiga,
            BetaLandBiome::Shrubland => shrubland,
            BetaLandBiome::Forest => forest,
            BetaLandBiome::Plains => plains,
            BetaLandBiome::SeasonalForest => seasonal_forest,
            BetaLandBiome::Rainforest => rainforest,
        }
    }
}

impl ColumnBiomes {
    pub fn new(
        source: &BiomeSource,
        multi_noise: impl FnOnce(
            &MultiNoiseBiomeSource,
        ) -> Result<Arc<MultiNoiseBiomeTable>, BiomeTableError>,
        end: EndBiomes,
    ) -> Result<Self, BiomeTableError> {
        Ok(match source {
            BiomeSource::MultiNoise(multi) => Self::MultiNoise(multi_noise(multi)?),
            BiomeSource::Fixed { biome } => Self::Fixed(biome.narrow()?),
            BiomeSource::Beta {
                land_biomes,
                lookup,
            } => Self::Beta(BetaBiomes::new(land_biomes, lookup)?),
            BiomeSource::TheEnd => Self::TheEnd(end.try_map(narrow_biome_number)?),
        })
    }

    pub fn source_biome_at(
        &self,
        noise_router: &NoiseRouter,
        workspace: &mut Workspace,
        quart: QuartPos,
    ) -> u8 {
        match self {
            Self::MultiNoise(table) => {
                let target = climate_target_at(noise_router, workspace, quart.x, quart.y, quart.z);
                table.biome_at(target)
            }
            Self::Fixed(biome) => *biome,
            Self::Beta(beta) => {
                let volume = SampleGrid::new(
                    IVec3::ONE,
                    IVec3::new(quart.x << 2, 0, quart.z << 2),
                    GridStep::ONE,
                );
                let mut climate = [0.0f32; 2];
                noise_router.fill_roots(
                    workspace,
                    &volume,
                    &[TEMPERATURE, VEGETATION],
                    &mut climate,
                );
                let [temperature, rain] = climate;
                beta.biome_at(temperature, rain)
            }
            Self::TheEnd(end) => end.at(
                noise_router,
                workspace,
                IVec3::new(quart.x, quart.y, quart.z),
            ),
        }
    }

    pub fn stored_biome_at(
        &self,
        noise_router: &NoiseRouter,
        buffers: &mut BiomeBuffers,
        zoom_seed: i64,
        sections: Range<i32>,
        at: BlockPos,
    ) -> u8 {
        let Range { start, end } = sections;
        let y = at.y.min(end * 16 - 1).max(start * 16);
        upscale_at(zoom_seed, BlockPos::new(at.x, y, at.z), |quart| {
            let row = quart.y.min(end * 4 - 1).max(start * 4);
            let quart = QuartPos::new(quart.x, row, quart.z);
            self.source_biome_at(noise_router, buffers.workspace(), quart)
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

pub fn column_biome_palettes(
    noise_router: &NoiseRouter,
    biomes: &ColumnBiomes,
    climate: Option<&ClimateBox>,
    col: ColumnPos,
    y_sections: &[i32],
    fiddle: &mut FiddleCache,
    buffers: &mut BiomeBuffers,
) -> Result<(Vec<BiomePalette>, bool), ClimateSampleError> {
    Ok(match biomes {
        ColumnBiomes::MultiNoise(table) => {
            let palettes = multi_noise_palettes(
                noise_router,
                table,
                climate,
                col,
                y_sections,
                fiddle,
                buffers,
            )?;
            (palettes, true)
        }
        ColumnBiomes::Fixed(biome) => (
            vec![BiomePalette::homogeneous(*biome); y_sections.len()],
            true,
        ),
        ColumnBiomes::Beta(beta) => {
            let (block_x, block_z) = (col.x * 16, col.z * 16);
            let grid = beta_biome_grid(noise_router, beta, block_x, block_z, buffers);
            (
                upscale_column(grid, noise_router, y_sections, fiddle),
                false,
            )
        }
        ColumnBiomes::TheEnd(end) => {
            let (block_x, block_z) = (col.x * 16, col.z * 16);
            let grid = end_biome_grid(noise_router, end, block_x, block_z, y_sections, buffers)?;
            (upscale_column(grid, noise_router, y_sections, fiddle), true)
        }
    })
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
) -> Result<Vec<BiomePalette>, ClimateSampleError> {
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
}

pub fn multi_noise_grid(
    noise_router: &NoiseRouter,
    table: &MultiNoiseBiomeTable,
    climate: Option<&ClimateBox>,
    col: ColumnPos,
    y_sections: &[i32],
    buffers: &mut BiomeBuffers,
) -> Result<BiomeGrid, ClimateSampleError> {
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
) -> Result<R, ClimateSampleError> {
    let (Some(&first), Some(&last)) = (y_sections.first(), y_sections.last()) else {
        return Err(ClimateSampleError::NoSections);
    };
    let spans_sections = |window: &BiomeWindow<'_>| {
        let volume = window.volume();
        volume.min_block().y == first * 16 && volume.size().y == (last - first + 1) * 4
    };
    let shared = climate.and_then(|climate| climate.window(col));
    if let Some(window) = shared.filter(spans_sections) {
        return Ok(lend(window));
    }
    let BiomeBuffers { climate, alone, .. } = buffers;
    let window = alone.sample_column(noise_router, table, col, y_sections, climate)?;
    Ok(lend(window))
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

pub fn end_biome_grid<'b>(
    noise_router: &NoiseRouter,
    end: &EndBiomes<u8>,
    block_x: i32,
    block_z: i32,
    y_sections: &[i32],
    buffers: &'b mut BiomeBuffers,
) -> Result<BiomeWindow<'b>, ClimateSampleError> {
    use ClimateSampleError::{NoSections, OutOfRange};
    let (Some(&first), Some(&last)) = (y_sections.first(), y_sections.last()) else {
        return Err(NoSections);
    };
    let rows = || last.checked_sub(first)?.checked_add(1)?.checked_mul(4);
    let rows = rows().ok_or(OutOfRange)?;
    let row_count = usize::try_from(rows)
        .ok()
        .and_then(NonZeroUsize::new)
        .ok_or(OutOfRange)?;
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
        return Ok(BiomeWindow::new(volume, volume, 0, 0, ids));
    }
    let centres = SampleGrid::new(
        IVec3::new(3, rows, 3),
        IVec3::new(chunk_x * 16 - 8, first * 16, chunk_z * 16 - 8),
        EROSION_CENTRE_STEP,
    );
    erosion.clear();
    erosion.resize(centres.len(), 0.0);
    noise_router.fill_roots(&mut climate.ws, &centres, &[EROSION], erosion);

    ids.resize(volume.len(), 0);
    let mut rest = erosion.as_slice();
    let centre_columns = core::iter::from_fn(|| rest.split_off(..row_count.get()));
    let centre_cells = (-1..=1).flat_map(|dz| (-1..=1).map(move |dx| (dx, dz)));
    for (column, (dx, dz)) in centre_columns.zip(centre_cells) {
        let mut rest = ids.as_mut_slice();
        let quart_columns = core::iter::from_fn(|| rest.split_off_mut(..row_count.get()));
        let quart_cells = (0..6).flat_map(|z| (0..6).map(move |x| (x, z)));
        for (quart, (x, z)) in quart_columns.zip(quart_cells) {
            let quart_chunk_x = volume.block_x(x) >> 4;
            let quart_chunk_z = volume.block_z(z) >> 4;
            if (quart_chunk_x - chunk_x, quart_chunk_z - chunk_z) != (dx, dz) {
                continue;
            }
            for (id, &erosion) in quart.iter_mut().zip(column) {
                *id = end.pick(quart_chunk_x, quart_chunk_z, || f64::from(erosion));
            }
        }
    }
    Ok(BiomeWindow::new(volume, volume, 0, 0, ids))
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
    use crate::column_biomes::{BiomeGrid, upscale_biomes};
    use glam::IVec3;
    use mcrs_minecraft_biome::quart_pos::QuartPos;
    use mcrs_minecraft_biome::zoom::{FiddleCache, obfuscate_seed, quart_cell};
    use mcrs_minecraft_chunk::{PalettedContainer, VoxelPalette};
    use mcrs_minecraft_noise::sample_grid::GridStep;
    use mcrs_minecraft_noise::sample_grid::SampleGrid;
    use mcrs_voxel::BlockPos;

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
}
