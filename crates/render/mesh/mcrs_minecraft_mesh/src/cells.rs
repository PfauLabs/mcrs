use crate::biome_tint::BlockColors;
use glam::IVec3;
use mcrs_minecraft_core::{CardinalLight, put};
use mcrs_minecraft_mesh_block::block::{AIR, BlockInfo, face_hidden};
use mcrs_minecraft_mesh_block::smooth_light::{CellLight, LightState, Sample, SmoothLight};
use mcrs_minecraft_mesh_format::face_shade::face_normal;
use mcrs_minecraft_mesh_format::pack::SECTION_SIZE;
use mcrs_minecraft_volume::{BlockVolume, LightVolume, SectionBlocks, Unavailable};
use mcrs_voxel::{BlockPos, LocalPos, SectionPos};

pub(super) const BORDER: usize = SECTION_SIZE + 2;
pub(super) const BORDER_VOLUME: usize = BORDER * BORDER * BORDER;
pub(super) const COLUMNS: usize = BORDER * BORDER;

pub(super) type AxisColumns = [[u32; COLUMNS]; 3];

const APRON: usize = SECTION_SIZE + 4;
const APRON_VOLUME: usize = APRON * APRON * APRON;

pub(super) const FLUID_KINDS: usize = 2;

pub(super) const FLUID_AMOUNT: u8 = 0x0f;
pub(super) const FLUID_LAVA: u8 = 0x10;

pub(super) const COVER_SEE_THROUGH: u8 = 1 << 6;

const OPEN_SKY: u8 = 0x0f;

#[inline]
pub(super) fn fluid_kind(cell: u8) -> usize {
    usize::from(cell & FLUID_LAVA != 0)
}

pub(super) struct Cells {
    pub(super) states: Box<[u16; BORDER_VOLUME]>,
    pub(super) choices: Box<[u32; BORDER_VOLUME]>,
    pub(super) occludes: Box<[bool; BORDER_VOLUME]>,
    light_states: Box<[LightState; APRON_VOLUME]>,
    pub(super) light: Box<[u8; BORDER_VOLUME]>,
    pub(super) cube_columns: Box<AxisColumns>,
    pub(super) occlude_columns: Box<AxisColumns>,
    pub(super) lowered_columns: Box<[u32; COLUMNS]>,
    pub(super) fluid: Box<[u8; BORDER_VOLUME]>,
    pub(super) cover: Box<[u8; BORDER_VOLUME]>,
    pub(super) fluid_kinds: u8,
    pub(super) fluid_columns: Box<[AxisColumns; FLUID_KINDS]>,
}

impl Cells {
    pub(super) fn new() -> Self {
        Self {
            states: Box::new([0; BORDER_VOLUME]),
            choices: Box::new([0; BORDER_VOLUME]),
            occludes: Box::new([false; BORDER_VOLUME]),
            light_states: Box::new([LightState::AIR; APRON_VOLUME]),
            light: Box::new([0; BORDER_VOLUME]),
            cube_columns: Box::new([[0; COLUMNS]; 3]),
            occlude_columns: Box::new([[0; COLUMNS]; 3]),
            lowered_columns: Box::new([0; COLUMNS]),
            fluid: Box::new([0; BORDER_VOLUME]),
            cover: Box::new([0; BORDER_VOLUME]),
            fluid_kinds: 0,
            fluid_columns: Box::new([[[0; COLUMNS]; 3]; FLUID_KINDS]),
        }
    }

    pub(super) fn load<W>(&mut self, world: &W, catalog: &[BlockInfo], base: [i32; 3])
    where
        W: BlockVolume + LightVolume,
    {
        let origin = SectionPos::from(BlockPos::new(base[0], base[1], base[2]));
        let around: [_; 27] = std::array::from_fn(|i| {
            let (dx, dy, dz) = (i as i32 % 3 - 1, i as i32 / 9 - 1, i as i32 / 3 % 3 - 1);
            world
                .section(SectionPos::new(origin.x + dx, origin.y + dy, origin.z + dz))
                .ok()
        });
        let block = |pos: BlockPos| {
            let at = SectionPos::from(pos);
            let (dx, dy, dz) = (
                at.x - origin.x + 1,
                at.y - origin.y + 1,
                at.z - origin.z + 1,
            );
            around
                .get((dy * 9 + dz * 3 + dx) as usize)
                .and_then(Option::as_ref)
                .map_or(0, |section| section.get(LocalPos::from(pos)).number())
        };
        *self.cube_columns = [[0; COLUMNS]; 3];
        *self.occlude_columns = [[0; COLUMNS]; 3];
        *self.lowered_columns = [0; COLUMNS];
        *self.fluid_columns = [[[0; COLUMNS]; 3]; FLUID_KINDS];
        self.fluid_kinds = 0;
        for y in -1..=SECTION_SIZE as i32 {
            for z in -1..=SECTION_SIZE as i32 {
                for x in -1..=SECTION_SIZE as i32 {
                    let pos = BlockPos::new(base[0] + x, base[1] + y, base[2] + z);
                    let state = block(pos);
                    let (state, info) = match catalog.get(state as usize) {
                        Some(info) => (state, info),
                        None => (0, block_info(catalog, 0)),
                    };
                    let choice = info.choice_at([pos.x, pos.y, pos.z]);
                    self.put(
                        [x, y, z],
                        state,
                        info,
                        choice,
                        light_or_open_sky(world, pos),
                    );
                }
            }
        }

        let apron = -2..=SECTION_SIZE as i32 + 1;
        for y in apron.clone() {
            for z in apron.clone() {
                for x in apron.clone() {
                    if border(x) && border(y) && border(z) {
                        continue;
                    }
                    let state =
                        block(BlockPos::new(base[0] + x, base[1] + y, base[2] + z)) as usize;
                    let light = catalog
                        .get(state)
                        .map_or(LightState::AIR, |info| info.light);
                    put(&mut *self.light_states, apron_index(x, y, z), light);
                }
            }
        }
    }

    #[inline]
    fn put(&mut self, at: [i32; 3], state: u16, info: &BlockInfo, choice: u32, light: u8) {
        let [x, y, z] = at;
        let index = border_index(x, y, z);
        put(&mut *self.states, index, state);
        put(&mut *self.choices, index, choice);
        put(&mut *self.occludes, index, info.occludes);
        put(&mut *self.light_states, apron_index(x, y, z), info.light);
        put(&mut *self.light, index, light);

        let (cube, drop) = info.cube_of(choice);
        let see_through = cube.is_some() && drop == 0 && !info.occludes;
        let cover = info.sturdy | if see_through { COVER_SEE_THROUGH } else { 0 };
        put(&mut *self.cover, index, cover);
        if cube.is_some() {
            mark(&mut self.cube_columns, at);
            if drop != 0 {
                set_bit(&mut *self.lowered_columns, column_index(1, x, y, z), y);
            }
        }
        if info.occludes {
            mark(&mut self.occlude_columns, at);
        }

        let Some(fluid) = info.fluid else {
            put(&mut *self.fluid, index, 0);
            return;
        };
        let fluid = fluid.amount | if fluid.lava { FLUID_LAVA } else { 0 };
        put(&mut *self.fluid, index, fluid);
        if fluid == 0 {
            return;
        }
        let kind = fluid_kind(fluid);
        if at.into_iter().all(inside) {
            self.fluid_kinds |= 1 << kind;
        }
        if let Some(columns) = self.fluid_columns.get_mut(kind) {
            mark(columns, at);
        }
    }

    #[inline]
    pub(super) fn sample(&self, at: [i32; 3], offset: IVec3) -> Sample {
        let [x, y, z] = (IVec3::from_array(at) + offset).to_array();
        let state = cell(&*self.light_states, apron_index(x, y, z));
        let light = if border(x) && border(y) && border(z) {
            CellLight::from_packed(cell(&*self.light, border_index(x, y, z)))
        } else {
            CellLight::default()
        };
        Sample { state, light }
    }
}

pub(super) struct Section<'a, W> {
    pub(super) cells: &'a Cells,
    pub(super) catalog: &'a [BlockInfo],
    pub(super) colors: BlockColors<'a, W>,
    pub(super) smooth_light: SmoothLight,
    pub(super) shade: CardinalLight,
}

impl<W> Section<'_, W> {
    #[inline]
    pub(super) fn block(&self, index: usize) -> &BlockInfo {
        block_info(self.catalog, cell(&*self.cells.states, index))
    }

    #[inline]
    pub(super) fn hidden(&self, block: &BlockInfo, at: [i32; 3], face: usize) -> bool {
        face_hidden(block, self.block(front_index(at, face)), face)
    }
}

pub(super) fn emits_nothing<W>(world: &W, catalog: &[BlockInfo], section: [i32; 3]) -> bool
where
    W: BlockVolume,
{
    let mut shared = None;
    for i in 0..27i32 {
        let at = SectionPos::new(
            section[0] + i % 3 - 1,
            section[1] + i / 9 - 1,
            section[2] + i / 3 % 3 - 1,
        );
        let state = match world.section(at) {
            Ok(blocks) => match blocks.uniform() {
                Some(state) => state.number(),
                None => return false,
            },
            Err(_) => 0,
        };
        if *shared.get_or_insert(state) != state {
            return false;
        }
    }
    let info = catalog
        .get(shared.unwrap_or(0) as usize)
        .unwrap_or_else(|| block_info(catalog, 0));
    info.cube.is_none()
        && info.faces.is_none()
        && info.quads.is_empty()
        && info.fluid.is_none()
        && info.variants.is_none()
        && !info.occludes
}

#[inline]
fn block_info(catalog: &[BlockInfo], state: u16) -> &BlockInfo {
    catalog.get(state as usize).unwrap_or(&AIR)
}

#[inline]
pub(super) fn cell<T: Copy + Default>(cells: &[T], index: usize) -> T {
    cells.get(index).copied().unwrap_or_default()
}

#[inline]
fn set_bit(columns: &mut [u32], column: usize, along: i32) {
    if let Some(column) = columns.get_mut(column) {
        *column |= 1 << (along + 1);
    }
}

#[inline]
pub(super) fn mark(columns: &mut AxisColumns, [x, y, z]: [i32; 3]) {
    for (axis, (columns, along)) in columns.iter_mut().zip([x, y, z]).enumerate() {
        set_bit(columns, column_index(axis, x, y, z), along);
    }
}

#[inline]
fn inside(coordinate: i32) -> bool {
    (0..SECTION_SIZE as i32).contains(&coordinate)
}

#[inline]
fn border(coordinate: i32) -> bool {
    (-1..=SECTION_SIZE as i32).contains(&coordinate)
}

#[inline]
fn apron_index(x: i32, y: i32, z: i32) -> usize {
    ((y + 2) as usize * APRON + (z + 2) as usize) * APRON + (x + 2) as usize
}

#[inline]
pub(super) fn border_index(x: i32, y: i32, z: i32) -> usize {
    ((y + 1) as usize) * BORDER * BORDER + ((z + 1) as usize) * BORDER + (x + 1) as usize
}

#[inline]
fn light_or_open_sky(world: &impl LightVolume, pos: BlockPos) -> u8 {
    match world.light(pos) {
        Ok(light) => light,
        Err(Unavailable::Outside | Unavailable::Unloaded | Unavailable::Foreign) => OPEN_SKY,
    }
}

#[inline]
pub(super) fn front_index([x, y, z]: [i32; 3], face: usize) -> usize {
    let [nx, ny, nz] = face_normal(face);
    border_index(x + nx, y + ny, z + nz)
}

#[inline]
pub(super) fn column_index(axis: usize, x: i32, y: i32, z: i32) -> usize {
    let (p, q) = match axis {
        0 => (y, z),
        1 => (x, z),
        _ => (x, y),
    };
    (p + 1) as usize * BORDER + (q + 1) as usize
}

#[inline]
pub(super) fn section_cell(x: i32, y: i32, z: i32) -> usize {
    (y as usize * SECTION_SIZE + z as usize) * SECTION_SIZE + x as usize
}
