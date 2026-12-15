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

const QUARTS_PER_COLUMN: u8 = 4;
pub(crate) const QUART_STEP: GridStep = GridStep::of(IVec3::splat(4)).unwrap();
const WINDOW: u8 = QUARTS_PER_COLUMN + 2;
const MAX_COLUMNS: u16 = 64;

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
    values: &'v [f32],
    columns: usize,
    height: NonZeroUsize,
}

struct RootColumn<'v> {
    rows: [&'v [f32]; 6],
}

struct FlatColumn<'v> {
    target: TargetPoint,
    depths: &'v [f32],
}

impl<'v> Roots<'v> {
    fn columns(&self) -> impl Iterator<Item = RootColumn<'v>> + use<'v> {
        let height = self.height.get();
        let count = self.columns;
        let mut rest = self.values;
        let all = core::iter::from_fn(move || rest.split_off(..height));
        let mut rows: [_; 6] = core::array::from_fn(|root| all.clone().skip(root * count));
        core::iter::from_fn(move || {
            let [temperature, vegetation, continents, erosion, depth, ridges] = &mut rows;
            Some(RootColumn {
                rows: [
                    temperature.next()?,
                    vegetation.next()?,
                    continents.next()?,
                    erosion.next()?,
                    depth.next()?,
                    ridges.next()?,
                ],
            })
        })
        .take(count)
    }
}

impl<'v> RootColumn<'v> {
    fn flat(&self) -> Option<FlatColumn<'v>> {
        let [temperature, vegetation, continents, erosion, depth, ridges] = self.rows;
        let level = |row: &[f32]| {
            let (first, rest) = row.split_first()?;
            rest.iter()
                .all(|value| value.to_bits() == first.to_bits())
                .then_some(*first)
        };
        Some(FlatColumn {
            target: TargetPoint::new(
                level(temperature)?,
                level(vegetation)?,
                level(continents)?,
                level(erosion)?,
                *depth.first()?,
                level(ridges)?,
            ),
            depths: depth,
        })
    }

    fn targets(&self) -> impl Iterator<Item = TargetPoint> + use<'v> {
        let [temperature, vegetation, continents, erosion, depth, ridges] = self.rows;
        (temperature.iter().zip(vegetation).zip(continents))
            .zip(erosion.iter().zip(depth).zip(ridges))
            .map(|(((&t, &v), &c), ((&e, &d), &r))| TargetPoint::new(t, v, c, e, d, r))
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

    fn resample<I>(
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
        let columns = columns.into_iter();
        let layout = BoxLayout::of(columns.clone(), y_sections)?;
        let ClimateBuffers { ws, roots, quarts } = buffers;
        let roots = layout.fill_roots(noise_router, ws, roots);
        self.members.clear();
        self.members.extend(layout.members().map(|member| {
            let col = layout.column(member);
            if columns.clone().any(|listed| listed == col) {
                Member::Shared
            } else {
                Member::Absent
            }
        }));
        quarts.clear();
        quarts.resize(layout.quart_count(), Quart::Outside);
        for (member, at) in self.members.iter().zip(layout.members()) {
            if matches!(member, Member::Shared) {
                layout
                    .window(quarts.iter_mut(), at)
                    .for_each(|quart| *quart = Quart::Inside);
            }
        }
        layout.reset_ids(&mut self.ids);
        search_shared(table, &roots, &mut self.ids, quarts);
        for (member, at) in self.members.iter_mut().zip(layout.members()) {
            let tied = || {
                layout
                    .window(quarts.iter(), at)
                    .any(|quart| *quart == Quart::Tied)
            };
            if matches!(member, Member::Shared) && tied() {
                let mut ids = Vec::with_capacity(
                    roots.height.get() * usize::from(WINDOW) * usize::from(WINDOW),
                );
                sample_alone(table, layout.window(roots.columns(), at), &mut ids);
                *member = Member::Alone(ids);
            }
        }
        self.settle(&layout);
        Ok(())
    }

    pub(crate) fn sample_column(
        &mut self,
        noise_router: &NoiseRouter,
        table: &MultiNoiseBiomeTable,
        col: ColumnPos,
        y_sections: &[i32],
        buffers: &mut ClimateBuffers,
    ) -> Result<BiomeWindow<'_>, ClimateSampleError> {
        let layout = BoxLayout::of(core::iter::once(col), y_sections)?;
        let ClimateBuffers { ws, roots, quarts } = buffers;
        let roots = layout.fill_roots(noise_router, ws, roots);
        quarts.clear();
        quarts.resize(layout.quart_count(), Quart::Inside);
        layout.reset_ids(&mut self.ids);
        search_shared(table, &roots, &mut self.ids, quarts);
        if quarts.contains(&Quart::Tied) {
            self.ids.clear();
            sample_alone(table, roots.columns(), &mut self.ids);
        }
        self.members.clear();
        self.members.push(Member::Shared);
        self.settle(&layout);
        Ok(BiomeWindow::new(self.volume, self.volume, 0, 0, &self.ids))
    }

    fn settle(&mut self, layout: &BoxLayout) {
        self.volume = layout.volume;
        self.min = layout.min;
        self.columns_x = i32::from(layout.columns_x);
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
        let quarts = i32::from(QUARTS_PER_COLUMN);
        let window = SampleGrid::new(
            IVec3::new(i32::from(WINDOW), self.volume.size().y, i32::from(WINDOW)),
            IVec3::new(col.x * 16 - 4, origin.y, col.z * 16 - 4),
            QUART_STEP,
        );
        match self.members.get(member)? {
            Member::Absent => None,
            Member::Shared => Some(BiomeWindow::new(
                window,
                self.volume,
                column_x * quarts,
                column_z * quarts,
                &self.ids,
            )),
            Member::Alone(ids) => Some(BiomeWindow::new(window, window, 0, 0, ids)),
        }
    }
}

struct BoxLayout {
    min: ColumnPos,
    columns_x: u8,
    columns_z: u8,
    height: NonZeroUsize,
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
        let span = |min: i32, max: i32| {
            let span = max.checked_sub(min).and_then(|span| span.checked_add(1));
            u8::try_from(span.ok_or(OutOfRange)?).map_err(|_| TooManyColumns)
        };
        let columns_x = span(min.x, max.x)?;
        let columns_z = span(min.z, max.z)?;
        if u16::from(columns_x) * u16::from(columns_z) > MAX_COLUMNS {
            return Err(TooManyColumns);
        }
        let rows = || {
            last.checked_add(1)?.checked_mul(16)?;
            last.checked_sub(first)?
                .checked_add(1)?
                .checked_mul(i32::from(QUARTS_PER_COLUMN))
        };
        let rows = rows().ok_or(OutOfRange)?;
        let height = usize::try_from(rows)
            .ok()
            .and_then(NonZeroUsize::new)
            .ok_or(OutOfRange)?;
        let origin = || {
            Some(IVec3::new(
                window_origin(min.x, max.x)?,
                first.checked_mul(16)?,
                window_origin(min.z, max.z)?,
            ))
        };
        let quarts = |columns: u8| i32::from(columns) * i32::from(QUARTS_PER_COLUMN) + 2;
        let volume = SampleGrid::new(
            IVec3::new(quarts(columns_x), rows, quarts(columns_z)),
            origin().ok_or(OutOfRange)?,
            QUART_STEP,
        );
        Ok(Self {
            min,
            columns_x,
            columns_z,
            height,
            volume,
        })
    }

    fn reset_ids(&self, ids: &mut Vec<u8>) {
        ids.clear();
        ids.resize(self.volume.len(), 0);
    }

    fn quarts(columns: u8) -> usize {
        usize::from(columns) * usize::from(QUARTS_PER_COLUMN) + 2
    }

    fn quart_count(&self) -> usize {
        Self::quarts(self.columns_x) * Self::quarts(self.columns_z)
    }

    fn members(&self) -> impl Iterator<Item = (u8, u8)> + use<> {
        grid(0..self.columns_x, 0..self.columns_z)
    }

    fn column(&self, (x, z): (u8, u8)) -> ColumnPos {
        ColumnPos::new(self.min.x + i32::from(x), self.min.z + i32::from(z))
    }

    fn window<T>(
        &self,
        cells: impl Iterator<Item = T>,
        (column_x, column_z): (u8, u8),
    ) -> impl Iterator<Item = T> {
        let span = |column: u8| {
            let from = usize::from(column) * usize::from(QUARTS_PER_COLUMN);
            from..from + usize::from(WINDOW)
        };
        let (xs, zs) = (span(column_x), span(column_z));
        let last_z = zs.end;
        let quarts = grid(
            0..Self::quarts(self.columns_x),
            0..Self::quarts(self.columns_z),
        );
        cells
            .zip(quarts)
            .take_while(move |(_, (_, z))| *z < last_z)
            .filter(move |(_, (x, z))| xs.contains(x) && zs.contains(z))
            .map(|(cell, _)| cell)
    }

    fn fill_roots<'b>(
        &self,
        noise_router: &NoiseRouter,
        ws: &mut Workspace,
        roots: &'b mut Vec<f32>,
    ) -> Roots<'b> {
        roots.clear();
        roots.resize(CLIMATE_ROOTS.len() * self.volume.len(), 0.0);
        noise_router.fill_climate(ws, &self.volume, roots);
        Roots {
            values: roots,
            columns: self.quart_count(),
            height: self.height,
        }
    }
}

fn grid<T>(xs: Range<T>, zs: Range<T>) -> impl Iterator<Item = (T, T)>
where
    T: Copy,
    Range<T>: Iterator<Item = T> + Clone,
{
    zs.flat_map(move |z| xs.clone().map(move |x| (x, z)))
}

fn search_shared(
    table: &MultiNoiseBiomeTable,
    roots: &Roots<'_>,
    ids: &mut [u8],
    quarts: &mut [Quart],
) {
    let height = roots.height.get();
    let mut cursor = table.cursor();
    let mut rest = ids;
    let id_columns = core::iter::from_fn(|| rest.split_off_mut(..height));
    for ((column, quart), roots) in id_columns.zip(quarts).zip(roots.columns()) {
        if *quart == Quart::Outside {
            continue;
        }
        if let Some(flat) = roots.flat() {
            if cursor.find_unique_values_along_depth(flat.target, flat.depths, column)
                == ClimateMatch::Ambiguous
            {
                *quart = Quart::Tied;
            }
            continue;
        }
        for (id, target) in column.iter_mut().zip(roots.targets()) {
            match cursor.find_unique_value(target) {
                ClimateMatch::Unique(&found) => *id = found,
                ClimateMatch::Ambiguous => {
                    *quart = Quart::Tied;
                    break;
                }
            }
        }
    }
}

fn window_origin(min: i32, max: i32) -> Option<i32> {
    max.checked_add(1)?.checked_mul(16)?.checked_add(4)?;
    min.checked_mul(16)?.checked_sub(4)
}

fn sample_alone<'v>(
    table: &MultiNoiseBiomeTable,
    columns: impl Iterator<Item = RootColumn<'v>>,
    ids: &mut Vec<u8>,
) {
    let mut cursor = table.cursor();
    for column in columns {
        ids.extend(column.targets().map(|target| *cursor.find_value(target)));
    }
}
