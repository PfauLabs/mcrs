use crate::biome_window::BiomeWindow;
use crate::multi_noise_biomes::MultiNoiseBiomeTable;
use core::num::NonZeroUsize;
use core::ops::Range;
use glam::IVec3;
use mcrs_minecraft_biome::climate::{ClimateMatch, TargetPoint};
use mcrs_minecraft_noise::sample_grid::GridStep;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_function::CLIMATE_ROOTS;
use mcrs_minecraft_worldgen_density_router::NoiseRouter;
use mcrs_voxel::ColumnPos;

const QUARTS_PER_COLUMN: i32 = 4;
pub(crate) const QUART_STEP: GridStep = GridStep::of(IVec3::splat(4)).unwrap();
const WINDOW: i32 = QUARTS_PER_COLUMN + 2;
const MAX_COLUMNS: i32 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ClimateSampleError {
    #[error("the column lists no section")]
    NoSections,
    #[error("the climate sample lists no column")]
    NoColumns,
    #[error("the climate sample spans more than {MAX_COLUMNS} columns")]
    TooManyColumns,
    #[error("a column or section coordinate is out of range")]
    OutOfRange,
    #[error("no biome of the table matches the climate")]
    NoClimateMatch,
    #[error("the climate sample does not cover a quart of its columns")]
    Unsampled,
}

pub struct ClimateBox {
    volume: SampleGrid,
    min: ColumnPos,
    columns_x: i32,
    members: Vec<Member>,
    ids: Vec<u8>,
}

impl Default for ClimateBox {
    fn default() -> Self {
        Self {
            volume: SampleGrid::point(IVec3::ZERO),
            min: ColumnPos::new(0, 0),
            columns_x: 0,
            members: Vec::new(),
            ids: Vec::new(),
        }
    }
}

#[derive(Default)]
pub(crate) struct ClimateBuffers {
    pub(crate) ws: Workspace,
    roots: Vec<f32>,
    quarts: Vec<Quart>,
}

#[derive(Default)]
pub struct BiomeBuffers {
    pub(crate) climate: ClimateBuffers,
    pub(crate) alone: ClimateBox,
    pub(crate) beta_climate: Vec<f32>,
    pub(crate) erosion: Vec<f32>,
    pub(crate) ids: Vec<u8>,
}

impl BiomeBuffers {
    pub fn workspace(&mut self) -> &mut Workspace {
        &mut self.climate.ws
    }
}

#[derive(Clone)]
enum Member {
    Absent,
    Shared,
    Alone(Vec<u8>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Quart {
    Outside,
    Inside,
    Tied,
}

struct Roots<'v> {
    rows: [&'v [f32]; 6],
}

struct FlatColumn<'v> {
    target: TargetPoint,
    depths: &'v [f32],
}

impl<'v> Roots<'v> {
    fn flat_column(&self, at: usize, height: usize) -> Option<FlatColumn<'v>> {
        let [temperature, vegetation, continents, erosion, depth, ridges] = self.rows;
        for row in [temperature, vegetation, continents, erosion, ridges] {
            let (first, rest) = row.get(at..at + height)?.split_first()?;
            if rest.iter().any(|value| value.to_bits() != first.to_bits()) {
                return None;
            }
        }
        Some(FlatColumn {
            target: self.target(at)?,
            depths: depth.get(at..at + height)?,
        })
    }

    fn target(&self, at: usize) -> Option<TargetPoint> {
        let [temperature, vegetation, continents, erosion, depth, ridges] = self.rows;
        Some(TargetPoint::new(
            *temperature.get(at)?,
            *vegetation.get(at)?,
            *continents.get(at)?,
            *erosion.get(at)?,
            *depth.get(at)?,
            *ridges.get(at)?,
        ))
    }
}

impl ClimateBox {
    pub fn sample<I>(
        noise_router: &NoiseRouter,
        table: &MultiNoiseBiomeTable,
        columns: I,
        y_sections: &[i32],
        buffers: &mut BiomeBuffers,
    ) -> Result<Self, ClimateSampleError>
    where
        I: IntoIterator<Item = ColumnPos>,
        I::IntoIter: Clone,
    {
        let mut sampled = Self::default();
        sampled.resample(
            noise_router,
            table,
            columns,
            y_sections,
            &mut buffers.climate,
        )?;
        Ok(sampled)
    }

    pub(crate) fn resample<I>(
        &mut self,
        noise_router: &NoiseRouter,
        table: &MultiNoiseBiomeTable,
        columns: I,
        y_sections: &[i32],
        buffers: &mut ClimateBuffers,
    ) -> Result<(), ClimateSampleError>
    where
        I: IntoIterator<Item = ColumnPos>,
        I::IntoIter: Clone,
    {
        use ClimateSampleError::Unsampled;
        let columns = columns.into_iter();
        let BoxLayout {
            min,
            columns_x,
            columns_z,
            volume,
        } = BoxLayout::of(columns.clone(), y_sections)?;
        let size = volume.size();
        self.members.clear();
        self.members.resize(
            usize::try_from(columns_x * columns_z).map_err(|_| Unsampled)?,
            Member::Absent,
        );
        let quarts = &mut buffers.quarts;
        quarts.clear();
        quarts.resize(
            usize::try_from(size.x * size.z).map_err(|_| Unsampled)?,
            Quart::Outside,
        );
        for col in columns.clone() {
            let (column_x, column_z) = (col.x - min.x, col.z - min.z);
            let member = usize::try_from(column_z * columns_x + column_x).map_err(|_| Unsampled)?;
            *self.members.get_mut(member).ok_or(Unsampled)? = Member::Shared;
            for row in window_rows(size.x, column_x, column_z) {
                quarts
                    .get_mut(row.ok_or(Unsampled)?)
                    .ok_or(Unsampled)?
                    .fill(Quart::Inside);
            }
        }

        let points = NonZeroUsize::new(volume.len()).ok_or(Unsampled)?;
        buffers.roots.clear();
        buffers
            .roots
            .resize(CLIMATE_ROOTS.len() * points.get(), 0.0);
        noise_router.fill_climate(&mut buffers.ws, &volume, &mut buffers.roots);
        let mut rest = buffers.roots.as_slice();
        let mut rows = core::iter::from_fn(|| rest.split_off(..points.get()));
        let mut row = || rows.next().ok_or(Unsampled);
        let roots = Roots {
            rows: [row()?, row()?, row()?, row()?, row()?, row()?],
        };

        self.ids.clear();
        self.ids.resize(points.get(), 0);
        let height = usize::try_from(size.y).map_err(|_| Unsampled)?;
        search_shared(
            table,
            &roots,
            NonZeroUsize::new(height).ok_or(Unsampled)?,
            &mut self.ids,
            quarts,
        )?;
        for col in columns {
            let (column_x, column_z) = (col.x - min.x, col.z - min.z);
            let member = usize::try_from(column_z * columns_x + column_x).map_err(|_| Unsampled)?;
            let member = self.members.get_mut(member).ok_or(Unsampled)?;
            if !matches!(member, Member::Shared) {
                continue;
            }
            let mut tied = false;
            for row in window_rows(size.x, column_x, column_z) {
                tied |= quarts
                    .get(row.ok_or(Unsampled)?)
                    .ok_or(Unsampled)?
                    .contains(&Quart::Tied);
            }
            if tied {
                *member = Member::Alone(sample_alone(table, &roots, size, column_x, column_z)?);
            }
        }
        self.volume = volume;
        self.min = min;
        self.columns_x = columns_x;
        Ok(())
    }

    #[must_use]
    pub fn window(&self, col: ColumnPos) -> Option<BiomeWindow<'_>> {
        let column_x = col.x.checked_sub(self.min.x)?;
        let column_z = col.z.checked_sub(self.min.z)?;
        if !(0..self.columns_x).contains(&column_x) {
            return None;
        }
        let member = column_z
            .checked_mul(self.columns_x)?
            .checked_add(column_x)?;
        let member = usize::try_from(member).ok()?;
        let origin = self.volume.min_block();
        let window = SampleGrid::new(
            IVec3::new(WINDOW, self.volume.size().y, WINDOW),
            IVec3::new(col.x * 16 - 4, origin.y, col.z * 16 - 4),
            QUART_STEP,
        );
        match self.members.get(member)? {
            Member::Absent => None,
            Member::Shared => Some(BiomeWindow::new(
                window,
                self.volume,
                column_x * QUARTS_PER_COLUMN,
                column_z * QUARTS_PER_COLUMN,
                &self.ids,
            )),
            Member::Alone(ids) => Some(BiomeWindow::new(window, window, 0, 0, ids)),
        }
    }
}

struct BoxLayout {
    min: ColumnPos,
    columns_x: i32,
    columns_z: i32,
    volume: SampleGrid,
}

impl BoxLayout {
    fn of(
        mut columns: impl Iterator<Item = ColumnPos>,
        y_sections: &[i32],
    ) -> Result<Self, ClimateSampleError> {
        use ClimateSampleError::{NoColumns, NoSections, OutOfRange, TooManyColumns};
        let (Some(&first), Some(&last)) = (y_sections.first(), y_sections.last()) else {
            return Err(NoSections);
        };
        let start = columns.next().ok_or(NoColumns)?;
        let (min, max) = columns.fold((start, start), |(min, max), col| {
            (
                ColumnPos::new(min.x.min(col.x), min.z.min(col.z)),
                ColumnPos::new(max.x.max(col.x), max.z.max(col.z)),
            )
        });
        let span = |min: i32, max: i32| max.checked_sub(min)?.checked_add(1);
        let columns_x = span(min.x, max.x).ok_or(OutOfRange)?;
        let columns_z = span(min.z, max.z).ok_or(OutOfRange)?;
        if columns_x.checked_mul(columns_z).ok_or(OutOfRange)? > MAX_COLUMNS {
            return Err(TooManyColumns);
        }
        let height = || {
            last.checked_add(1)?.checked_mul(16)?;
            last.checked_sub(first)?
                .checked_add(1)?
                .checked_mul(QUARTS_PER_COLUMN)
        };
        let origin = || {
            Some(IVec3::new(
                window_origin(min.x, max.x)?,
                first.checked_mul(16)?,
                window_origin(min.z, max.z)?,
            ))
        };
        let volume = SampleGrid::new(
            IVec3::new(
                columns_x * QUARTS_PER_COLUMN + 2,
                height().ok_or(OutOfRange)?,
                columns_z * QUARTS_PER_COLUMN + 2,
            ),
            origin().ok_or(OutOfRange)?,
            QUART_STEP,
        );
        Ok(Self {
            min,
            columns_x,
            columns_z,
            volume,
        })
    }
}

fn search_shared(
    table: &MultiNoiseBiomeTable,
    roots: &Roots<'_>,
    height: NonZeroUsize,
    ids: &mut [u8],
    quarts: &mut [Quart],
) -> Result<(), ClimateSampleError> {
    use ClimateSampleError::{NoClimateMatch, Unsampled};
    let height = height.get();
    let mut cursor = table.cursor();
    let mut rest = &mut *ids;
    let id_columns = core::iter::from_fn(|| rest.split_off_mut(..height));
    let quart_columns = id_columns.zip(quarts);
    for ((column, quart), at) in quart_columns.zip((0..).step_by(height)) {
        if *quart == Quart::Outside {
            continue;
        }
        if let Some(flat) = roots.flat_column(at, height) {
            let found = cursor
                .find_unique_values_along_depth(flat.target, flat.depths, column)
                .ok_or(NoClimateMatch)?;
            if found == ClimateMatch::Ambiguous {
                *quart = Quart::Tied;
            }
            continue;
        }
        for (y, id) in column.iter_mut().enumerate() {
            let target = roots.target(at + y).ok_or(Unsampled)?;
            match cursor.find_unique_value(target).ok_or(NoClimateMatch)? {
                ClimateMatch::Unique(&found) => *id = found,
                ClimateMatch::Ambiguous => {
                    *quart = Quart::Tied;
                    break;
                }
            }
        }
    }
    Ok(())
}

fn window_origin(min: i32, max: i32) -> Option<i32> {
    max.checked_add(1)?.checked_mul(16)?.checked_add(4)?;
    min.checked_mul(16)?.checked_sub(4)
}

fn window_rows(
    size_x: i32,
    column_x: i32,
    column_z: i32,
) -> impl Iterator<Item = Option<Range<usize>>> {
    let z = column_z * QUARTS_PER_COLUMN;
    (z..z + WINDOW).map(move |z| {
        let from = usize::try_from(z * size_x + column_x * QUARTS_PER_COLUMN).ok()?;
        Some(from..from + WINDOW as usize)
    })
}

fn sample_alone(
    table: &MultiNoiseBiomeTable,
    roots: &Roots<'_>,
    size: IVec3,
    column_x: i32,
    column_z: i32,
) -> Result<Vec<u8>, ClimateSampleError> {
    use ClimateSampleError::{NoClimateMatch, Unsampled};
    let height = usize::try_from(size.y).map_err(|_| Unsampled)?;
    let mut cursor = table.cursor();
    let mut ids = Vec::with_capacity(height * (WINDOW * WINDOW) as usize);
    for row in window_rows(size.x, column_x, column_z) {
        for quart in row.ok_or(Unsampled)? {
            for y in 0..height {
                let target = roots.target(quart * height + y).ok_or(Unsampled)?;
                ids.push(*cursor.find_value(target).ok_or(NoClimateMatch)?);
            }
        }
    }
    Ok(ids)
}
