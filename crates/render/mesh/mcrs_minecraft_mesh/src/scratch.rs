use crate::biome_tint::{BlendLayers, BlockColors};
use crate::cube::set_corners;
use crate::model_groups::ModelGroups;
use crate::quad_sink::{Sink, axis_mut};
use crate::sweep::{FLUID_KEY, PASS_KEY, PASS_KEY_BITS, pack_quad};
use crate::tint_palette::TintPalette;
use glam::Vec3;
use mcrs_minecraft_core::CardinalLight;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_core::put;
use mcrs_minecraft_mesh_block::block::{AIR, BlockInfo, face_axes, face_direction, face_hidden};
use mcrs_minecraft_mesh_block::smooth_light::{
    self, CellLight, LightPath, LightState, Sample, SmoothLight,
};
use mcrs_minecraft_mesh_format::face_shade::face_normal;
use mcrs_minecraft_mesh_format::pack::{
    FACE_NONE, FACE_SPRITE, FACE_TINT, FACE_UV, FACE_WORDS, MODEL_STEPS, QUAD_WORDS,
};
use mcrs_minecraft_mesh_format::pack::{SECTION_SIZE, SECTION_VOLUME};
use mcrs_minecraft_mesh_format::pass::Pass;
use mcrs_minecraft_mesh_format::tint::Tint;
use mcrs_minecraft_volume::{BiomeVolume, BlockVolume, LightVolume, SectionBlocks, Unavailable};
use mcrs_voxel::{BlockPos, LocalPos, SectionPos};

pub(super) const BORDER: usize = SECTION_SIZE + 2;
pub(super) const BORDER_VOLUME: usize = BORDER * BORDER * BORDER;
pub(super) const COLUMNS: usize = BORDER * BORDER;

const APRON: usize = SECTION_SIZE + 4;
const APRON_VOLUME: usize = APRON * APRON * APRON;

pub(super) const FACE_GROUPS: usize = FACE_NONE as usize + 1;
pub(super) const FLUID_KINDS: usize = 2;

pub(super) const NOT_FLAT: u8 = 0xff;

pub(super) const FLUID_AMOUNT: u8 = 0x0f;
pub(super) const FLUID_LAVA: u8 = 0x10;

pub(super) const COVER_SEE_THROUGH: u8 = 1 << 6;

const OPEN_SKY: u8 = 0x0f;

const GRID: usize = SECTION_SIZE * SECTION_SIZE;

#[inline]
pub(super) fn fluid_kind(cell: u8) -> usize {
    usize::from(cell & FLUID_LAVA != 0)
}

pub struct Scratch {
    pub(super) states: Box<[u16; BORDER_VOLUME]>,
    pub(super) choices: Box<[u32; BORDER_VOLUME]>,
    pub(super) occludes: Box<[bool; BORDER_VOLUME]>,
    light_states: Box<[LightState; APRON_VOLUME]>,
    pub(super) light: Box<[u8; BORDER_VOLUME]>,
    pub(super) cube_columns: Box<[[u32; COLUMNS]; 3]>,
    pub(super) occlude_columns: Box<[[u32; COLUMNS]; 3]>,
    lowered_columns: Box<[u32; COLUMNS]>,
    pub(super) fluid: Box<[u8; BORDER_VOLUME]>,
    pub(super) cover: Box<[u8; BORDER_VOLUME]>,
    pub(super) fluid_kinds: u8,
    pub(super) fluid_columns: Box<[[[u32; COLUMNS]; 3]; FLUID_KINDS]>,
    pub(super) flat_columns: Box<[[[u32; COLUMNS]; 3]; FLUID_KINDS]>,
    pub(super) flat_drop: Box<[u8; SECTION_VOLUME]>,
    pub(super) sloped: Vec<Sloped>,
    pub(super) faces: Box<[u32; GRID]>,
    passes: Box<[u8; GRID]>,
    attrs: Box<[[u32; FACE_WORDS]; GRID]>,
    used: Box<[bool; GRID]>,
    greedy_by_pass: [Vec<[u32; QUAD_WORDS]>; Pass::COUNT],
    pub(super) section_faces: Vec<[u32; FACE_WORDS]>,
    pub(super) palette: TintPalette,
    pub(super) blend: BlendLayers,
    pub(super) models_by_pass: ModelGroups,
    pub(super) smooth_light: SmoothLight,
    pub(super) shade: CardinalLight,
    pub(super) output: OutputSizes,
}

#[derive(Copy, Clone, Default)]
pub(super) struct OutputSizes {
    pub(super) greedy: usize,
    pub(super) models: usize,
    pub(super) groups: usize,
}

pub(super) struct Sloped {
    pub(super) cell: [i32; 3],
    pub(super) corners: [f32; 4],
    pub(super) flow: Option<f32>,
}

pub(super) struct Face {
    pub(super) key: u8,
    pub(super) tint: Tint,
    pub(super) tint_at: [i32; 3],
    pub(super) words: [u32; FACE_WORDS],
}

#[derive(Copy, Clone)]
pub(super) enum Columns {
    Cubes,
    Fluid(usize),
}

impl Scratch {
    pub(crate) fn new() -> Self {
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
            flat_columns: Box::new([[[0; COLUMNS]; 3]; FLUID_KINDS]),
            flat_drop: Box::new([NOT_FLAT; SECTION_VOLUME]),
            sloped: Vec::new(),
            faces: Box::new([0; GRID]),
            passes: Box::new([0; GRID]),
            attrs: Box::new([[0; FACE_WORDS]; GRID]),
            used: Box::new([false; GRID]),
            greedy_by_pass: Default::default(),
            section_faces: Vec::new(),
            palette: TintPalette::new(),
            blend: BlendLayers::new(),
            models_by_pass: ModelGroups::default(),
            smooth_light: SmoothLight::default(),
            shade: CardinalLight::default(),
            output: OutputSizes::default(),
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

    #[expect(clippy::excessive_nesting, reason = "one pass reads each cell once")]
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
                    let index = border_index(x, y, z);
                    let pos = BlockPos::new(base[0] + x, base[1] + y, base[2] + z);
                    let state = block(pos);
                    let (state, info) = match catalog.get(state as usize) {
                        Some(info) => (state, info),
                        None => (0, block_info(catalog, 0)),
                    };
                    put(&mut *self.states, index, state);
                    let choice = info.choice_at([pos.x, pos.y, pos.z]);
                    put(&mut *self.choices, index, choice);
                    let (cube, drop) = info.cube_of(choice);
                    put(&mut *self.occludes, index, info.occludes);
                    put(&mut *self.light_states, apron_index(x, y, z), info.light);
                    let light = light_or_open_sky(world, pos);
                    put(&mut *self.light, index, light);
                    let fluid = info.fluid.map_or(0, |fluid| {
                        fluid.amount | if fluid.lava { FLUID_LAVA } else { 0 }
                    });
                    put(&mut *self.fluid, index, fluid);
                    let see_through = cube.is_some() && drop == 0 && !info.occludes;
                    let cover = info.sturdy | if see_through { COVER_SEE_THROUGH } else { 0 };
                    put(&mut *self.cover, index, cover);
                    if !info.occludes && cube.is_none() && fluid == 0 {
                        continue;
                    }
                    if fluid != 0 && inside(x) && inside(y) && inside(z) {
                        self.fluid_kinds |= 1 << fluid_kind(fluid);
                    }
                    let mut fluids = (fluid != 0)
                        .then(|| self.fluid_columns.get_mut(fluid_kind(fluid)))
                        .flatten();
                    for (axis, ((along, cubes), occluders)) in [x, y, z]
                        .into_iter()
                        .zip(self.cube_columns.iter_mut())
                        .zip(self.occlude_columns.iter_mut())
                        .enumerate()
                    {
                        let column = column_index(axis, x, y, z);
                        let bit = 1u32 << (along + 1);
                        if cube.is_some() {
                            set_bit(cubes, column, bit);
                            if axis == 1 && drop != 0 {
                                set_bit(&mut *self.lowered_columns, column, bit);
                            }
                        }
                        if info.occludes {
                            set_bit(occluders, column, bit);
                        }
                        if let Some(fluids) = fluids.as_mut().and_then(|f| f.get_mut(axis)) {
                            set_bit(fluids, column, bit);
                        }
                    }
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

    pub(super) fn sample(&self, x: i32, y: i32, z: i32) -> Sample {
        let state = cell(&*self.light_states, apron_index(x, y, z));
        let light = if border(x) && border(y) && border(z) {
            CellLight::from_packed(cell(&*self.light, border_index(x, y, z)))
        } else {
            CellLight::default()
        };
        Sample { state, light }
    }

    fn visible(&self, columns: Columns, axis: usize, column: usize, n_positive: bool) -> u32 {
        let along = |columns: &[[u32; COLUMNS]; 3]| {
            columns.get(axis).map_or(0, |columns| cell(columns, column))
        };
        let (own, blocker) = match columns {
            Columns::Cubes => (along(&self.cube_columns), along(&self.occlude_columns)),
            Columns::Fluid(kind) => (
                self.flat_columns.get(kind).map_or(0, along),
                self.fluid_columns.get(kind).map_or(0, along),
            ),
        };
        let front = if n_positive {
            blocker >> 1
        } else {
            blocker << 1
        };
        let shown = match columns {
            Columns::Cubes if axis == 1 && n_positive => {
                !front | cell(&*self.lowered_columns, column)
            }
            _ => !front,
        };
        own & shown
    }

    #[inline]
    pub(super) fn open(&self, slot: usize) -> Option<u8> {
        match (self.used.get(slot), self.passes.get(slot)) {
            (Some(false), Some(&key)) => Some(key),
            _ => None,
        }
    }

    pub(super) fn greedy_cubes(
        &mut self,
        catalog: &[BlockInfo],
        colors: &BlockColors<impl BiomeVolume>,
        sink: &mut Sink,
    ) {
        for face in 0..6usize {
            self.sweep(catalog, colors, sink, Columns::Cubes, face, face as u64);
        }
    }

    fn cube_face(&self, catalog: &[BlockInfo], local: [i32; 3], face: usize) -> Option<Face> {
        let here_index = border_index(local[0], local[1], local[2]);
        let here = cell(&*self.states, here_index);
        let info = block_info(catalog, here);
        let (cube, drop) = info.cube_of(cell(&*self.choices, here_index));
        let cube = cube?;
        let lowered_top = drop != 0 && face == Direction::Up as usize;
        if drop != 0 && face >= 2 {
            return None;
        }
        let front_index = front_index(local, face);
        let front_state = cell(&*self.states, front_index);
        if !lowered_top && face_hidden(info, block_info(catalog, front_state), face) {
            return None;
        }
        if info.self_culls && front_state == here {
            return None;
        }

        let cube = *cube.get(face)?;
        let height = 1.0 - f32::from(drop) / MODEL_STEPS;
        let direction = face_direction(face);
        let positions = smooth_light::corners(direction, Vec3::ZERO, Vec3::new(1.0, height, 1.0));
        let path = LightPath::choose(self.smooth_light, &info.light, info.ambient_occlusion);
        let cull = (!lowered_top).then_some(direction);
        let values = smooth_light::light_quad(path, &positions, direction, cull, |offset| {
            self.sample(
                local[0] + offset.x,
                local[1] + offset.y,
                local[2] + offset.z,
            )
        });
        let ao = values.occlusion.map(ao_code);
        let light = values.light.map(|light| light.with_emission(cube.emission));

        let mut words = [0u32; FACE_WORDS];
        FACE_SPRITE.set(&mut words, u64::from(cube.sprite));
        FACE_UV.set(&mut words, u64::from(cube.uv.bits()));
        set_corners(&mut words, ao, light);
        Some(Face {
            key: cube.pass | drop << PASS_KEY_BITS,
            tint: cube.tint,
            tint_at: [local[0], local[1] - info.tint_position.drop(), local[2]],
            words,
        })
    }

    fn tinted_face(
        &mut self,
        catalog: &[BlockInfo],
        colors: &BlockColors<impl BiomeVolume>,
        columns: Columns,
        local: [i32; 3],
        face: usize,
    ) -> Option<Face> {
        let mut found = match columns {
            Columns::Cubes => self.cube_face(catalog, local, face),
            Columns::Fluid(_) => self.fluid_face(catalog, local, face),
        }?;
        let cell = section_cell(local[0], local[1], local[2]);
        let tint = self.palette.index(found.tint, cell, || {
            colors.color(&mut self.blend, found.tint, found.tint_at)
        });
        FACE_TINT.set(&mut found.words, u64::from(tint));
        Some(found)
    }

    pub(super) fn sweep(
        &mut self,
        catalog: &[BlockInfo],
        colors: &BlockColors<impl BiomeVolume>,
        sink: &mut Sink,
        columns: Columns,
        face: usize,
        group_face: u64,
    ) {
        for quads in &mut self.greedy_by_pass {
            quads.clear();
        }
        let [n_axis, n_positive, ..] = face_axes(face);
        let n_positive = n_positive == 1;

        let mut occupied = 0u32;
        for gv in 0..SECTION_SIZE {
            for gu in 0..SECTION_SIZE {
                let mut local = [0i32; 3];
                face_axis(face, &mut local, gu, gv);
                let column = column_index(n_axis as usize, local[0], local[1], local[2]);
                let visible = self.visible(columns, n_axis as usize, column, n_positive);
                if let Some(faces) = self.faces.get_mut(gv * SECTION_SIZE + gu) {
                    *faces = visible;
                }
                occupied |= visible;
            }
        }

        for n in 0..SECTION_SIZE {
            let bit = 1u32 << (n + 1);
            if occupied & bit == 0 {
                continue;
            }
            let mut any = false;
            for gv in 0..SECTION_SIZE {
                for gu in 0..SECTION_SIZE {
                    let slot = gv * SECTION_SIZE + gu;
                    let shown = self.faces.get(slot).is_some_and(|faces| faces & bit != 0);
                    let found = if shown {
                        let mut local = [0i32; 3];
                        face_axis(face, &mut local, gu, gv);
                        *axis_mut(&mut local, n_axis) = n as i32;
                        self.tinted_face(catalog, colors, columns, local, face)
                    } else {
                        None
                    };
                    let (Some(used), Some(pass), Some(attrs)) = (
                        self.used.get_mut(slot),
                        self.passes.get_mut(slot),
                        self.attrs.get_mut(slot),
                    ) else {
                        continue;
                    };
                    match found {
                        Some(Face { key, words, .. }) => {
                            *used = false;
                            *pass = key;
                            *attrs = words;
                            any = true;
                        }
                        None => *used = true,
                    }
                }
            }
            if any {
                self.merge_slice(face, n);
            }
        }

        for (pass, quads) in Pass::ALL.into_iter().zip(&self.greedy_by_pass) {
            sink.greedy(pass, group_face, quads);
        }
    }

    fn merge_slice(&mut self, face: usize, n: usize) {
        for gv in 0..SECTION_SIZE {
            let mut gu = 0usize;
            while gu < SECTION_SIZE {
                let slot = gv * SECTION_SIZE + gu;
                let Some(key) = self.open(slot) else {
                    gu += 1;
                    continue;
                };
                let mut w = 1;
                while gu + w < SECTION_SIZE && self.open(slot + w) == Some(key) {
                    w += 1;
                }
                let dropped_side = face >= 2 && (key & !FLUID_KEY) >> PASS_KEY_BITS != 0;
                let mut h = 1;
                while !dropped_side
                    && gv + h < SECTION_SIZE
                    && (0..w).all(|i| self.open((gv + h) * SECTION_SIZE + gu + i) == Some(key))
                {
                    h += 1;
                }
                let base = self.section_faces.len() as u32;
                for dv in 0..h {
                    let row = (gv + dv) * SECTION_SIZE + gu;
                    if let (Some(used), Some(attrs)) = (
                        self.used.get_mut(row..row + w),
                        self.attrs.get(row..row + w),
                    ) {
                        used.fill(true);
                        self.section_faces.extend_from_slice(attrs);
                    }
                }
                if let Some(quads) = self.greedy_by_pass.get_mut((key & PASS_KEY) as usize) {
                    quads.push(pack_quad(
                        face,
                        n,
                        gu,
                        gv,
                        w,
                        h,
                        base,
                        (key & !FLUID_KEY) >> PASS_KEY_BITS,
                        key & FLUID_KEY != 0,
                    ));
                }
                gu += w;
            }
        }
    }
}

impl Default for Scratch {
    fn default() -> Self {
        Self::new()
    }
}

fn ao_code(occlusion: f32) -> u32 {
    let byte = u32::from(smooth_light::shade_byte(occlusion, 1.0));
    debug_assert_eq!(
        (255 - byte) % 51,
        0,
        "{occlusion} is a mean of four shades of 0.2 or 1.0"
    );
    (255 - byte) / 51
}

#[inline]
pub(super) fn block_info(catalog: &[BlockInfo], state: u16) -> &BlockInfo {
    catalog.get(state as usize).unwrap_or(&AIR)
}

#[inline]
pub(super) fn cell<T: Copy + Default>(cells: &[T], index: usize) -> T {
    cells.get(index).copied().unwrap_or_default()
}

#[inline]
pub(super) fn set_bit(columns: &mut [u32], column: usize, bit: u32) {
    if let Some(column) = columns.get_mut(column) {
        *column |= bit;
    }
}

#[inline]
pub(super) fn inside(coordinate: i32) -> bool {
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

#[inline]
pub(super) fn grid_to_local(grid: usize, positive: bool) -> i32 {
    if positive {
        grid as i32
    } else {
        (SECTION_SIZE - 1 - grid) as i32
    }
}

#[inline]
fn face_axis(face: usize, local: &mut [i32; 3], gu: usize, gv: usize) {
    let [_, _, u_axis, u_positive, v_axis, v_positive] = face_axes(face);
    *axis_mut(local, u_axis) = grid_to_local(gu, u_positive == 1);
    *axis_mut(local, v_axis) = grid_to_local(gv, v_positive == 1);
}
