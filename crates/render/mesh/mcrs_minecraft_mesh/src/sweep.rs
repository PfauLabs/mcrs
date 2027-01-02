use crate::biome_tint::BlendLayers;
use crate::cells::{AxisColumns, Cells, FLUID_KINDS, Section, cell, column_index, section_cell};
use crate::cube::cube_face;
use crate::face::{FLUID_KEY, Face, PASS_KEY_BITS};
use crate::fluid::{FluidSurfaces, group_face};
use crate::quad_sink::{Sink, axis_mut};
use crate::tint_palette::TintPalette;
use mcrs_minecraft_mesh_block::block::face_axes;
use mcrs_minecraft_mesh_format::pack::{
    FACE_TINT, FACE_WORDS, QUAD_DROP, QUAD_FACE, QUAD_FACE_BASE, QUAD_FLUID, QUAD_H, QUAD_W,
    QUAD_WORDS, QUAD_X, QUAD_Y, QUAD_Z, SECTION_SIZE, Value,
};
use mcrs_minecraft_mesh_format::pass::Pass;
use mcrs_minecraft_volume::BiomeVolume;

const PASS_KEY: u8 = (1 << PASS_KEY_BITS) - 1;

const GRID: usize = SECTION_SIZE * SECTION_SIZE;

#[derive(Copy, Clone)]
pub(super) enum FaceSource<'a> {
    Cubes,
    Fluid {
        surfaces: &'a FluidSurfaces,
        kind: usize,
    },
}

impl FaceSource<'_> {
    fn visible(self, cells: &Cells, axis: usize, column: usize, n_positive: bool) -> u32 {
        let along =
            |columns: &AxisColumns| columns.get(axis).map_or(0, |columns| cell(columns, column));
        let (own, blocker) = match self {
            Self::Cubes => (along(&cells.cube_columns), along(&cells.occlude_columns)),
            Self::Fluid { surfaces, kind } => (
                surfaces.flat(kind).map_or(0, along),
                cells.fluid_columns.get(kind).map_or(0, along),
            ),
        };
        let front = if n_positive {
            blocker >> 1
        } else {
            blocker << 1
        };
        let shown = match self {
            Self::Cubes if axis == 1 && n_positive => {
                !front | cell(&*cells.lowered_columns, column)
            }
            _ => !front,
        };
        own & shown
    }

    fn face<W>(self, section: &Section<W>, local: [i32; 3], face: usize) -> Option<Face> {
        match self {
            Self::Cubes => cube_face(section, local, face),
            Self::Fluid { surfaces, .. } => surfaces.face(section, local, face),
        }
    }

    fn group(self, face: usize) -> u64 {
        match self {
            Self::Cubes => face as u64,
            Self::Fluid { kind, .. } => group_face(kind, face),
        }
    }
}

pub(super) struct Greedy {
    visible: Box<[u32; GRID]>,
    keys: Box<[u8; GRID]>,
    attrs: Box<[[u32; FACE_WORDS]; GRID]>,
    used: Box<[bool; GRID]>,
    quads_by_pass: [Vec<[u32; QUAD_WORDS]>; Pass::COUNT],
    faces: Vec<[u32; FACE_WORDS]>,
    palette: TintPalette,
}

impl Greedy {
    pub(super) fn new() -> Self {
        Self {
            visible: Box::new([0; GRID]),
            keys: Box::new([0; GRID]),
            attrs: Box::new([[0; FACE_WORDS]; GRID]),
            used: Box::new([false; GRID]),
            quads_by_pass: Default::default(),
            faces: Vec::new(),
            palette: TintPalette::new(),
        }
    }

    pub(super) fn clear(&mut self) {
        self.faces.clear();
        self.palette.clear();
    }

    pub(super) fn sweep_fluids(
        &mut self,
        section: &Section<impl BiomeVolume>,
        blend: &mut BlendLayers,
        sink: &mut Sink,
        surfaces: &FluidSurfaces,
    ) {
        for kind in 0..FLUID_KINDS {
            if section.cells.fluid_kinds >> kind & 1 == 0 {
                continue;
            }
            for face in 0..6 {
                let source = FaceSource::Fluid { surfaces, kind };
                self.sweep(section, blend, sink, source, face);
            }
        }
    }

    pub(super) fn palette_faces(&self) -> usize {
        self.palette.face_count()
    }

    pub(super) fn faces(&self) -> Vec<[u32; FACE_WORDS]> {
        let mut faces = Vec::with_capacity(self.palette_faces() + self.faces.len());
        faces.extend(self.palette.faces());
        faces.extend_from_slice(&self.faces);
        faces
    }

    #[inline]
    fn open(&self, slot: usize) -> Option<u8> {
        match (self.used.get(slot), self.keys.get(slot)) {
            (Some(false), Some(&key)) => Some(key),
            _ => None,
        }
    }

    fn tinted_face(
        &mut self,
        section: &Section<impl BiomeVolume>,
        blend: &mut BlendLayers,
        source: FaceSource,
        local: [i32; 3],
        face: usize,
    ) -> Option<Face> {
        let mut found = source.face(section, local, face)?;
        let cell = section_cell(local[0], local[1], local[2]);
        let tint = self.palette.index(found.tint, cell, || {
            section.colors.color(blend, found.tint, found.tint_at)
        });
        FACE_TINT.set(&mut found.words, tint);
        Some(found)
    }

    pub(super) fn sweep(
        &mut self,
        section: &Section<impl BiomeVolume>,
        blend: &mut BlendLayers,
        sink: &mut Sink,
        source: FaceSource,
        face: usize,
    ) {
        for quads in &mut self.quads_by_pass {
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
                let visible = source.visible(section.cells, n_axis as usize, column, n_positive);
                if let Some(faces) = self.visible.get_mut(gv * SECTION_SIZE + gu) {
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
                    let shown = self.visible.get(slot).is_some_and(|faces| faces & bit != 0);
                    let found = if shown {
                        let mut local = [0i32; 3];
                        face_axis(face, &mut local, gu, gv);
                        *axis_mut(&mut local, n_axis) = n as i32;
                        self.tinted_face(section, blend, source, local, face)
                    } else {
                        None
                    };
                    let (Some(used), Some(pass), Some(attrs)) = (
                        self.used.get_mut(slot),
                        self.keys.get_mut(slot),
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

        for (pass, quads) in Pass::ALL.into_iter().zip(&self.quads_by_pass) {
            sink.greedy(pass, source.group(face), quads);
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
                let dropped_side = face >= 2 && drop_of(key) != 0;
                let mut h = 1;
                while !dropped_side
                    && gv + h < SECTION_SIZE
                    && (0..w).all(|i| self.open((gv + h) * SECTION_SIZE + gu + i) == Some(key))
                {
                    h += 1;
                }
                let base = self.faces.len() as u32;
                for dv in 0..h {
                    let row = (gv + dv) * SECTION_SIZE + gu;
                    if let (Some(used), Some(attrs)) = (
                        self.used.get_mut(row..row + w),
                        self.attrs.get(row..row + w),
                    ) {
                        used.fill(true);
                        self.faces.extend_from_slice(attrs);
                    }
                }
                if let Some(quads) = self.quads_by_pass.get_mut((key & PASS_KEY) as usize)
                    && let Some(quad) = pack_quad(face, n, [gu, gv], [w, h], base, key)
                {
                    quads.push(quad);
                }
                gu += w;
            }
        }
    }
}

#[inline]
fn drop_of(key: u8) -> u8 {
    (key & !FLUID_KEY) >> PASS_KEY_BITS
}

#[inline]
fn grid_to_local(grid: usize, positive: bool) -> i32 {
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

#[inline]
fn quad_anchor(face: usize, n: usize, gu: usize, gv: usize) -> [i32; 3] {
    let [n_axis, n_positive, u_axis, u_positive, v_axis, v_positive] = face_axes(face);
    let mut local = [0i32; 3];
    *axis_mut(&mut local, n_axis) = n as i32 + if n_positive == 1 { 1 } else { 0 };
    *axis_mut(&mut local, u_axis) = if u_positive == 1 {
        gu as i32
    } else {
        SECTION_SIZE as i32 - gu as i32
    };
    *axis_mut(&mut local, v_axis) = if v_positive == 1 {
        gv as i32
    } else {
        SECTION_SIZE as i32 - gv as i32
    };
    local
}

#[inline]
fn pack_quad(
    face: usize,
    n: usize,
    [gu, gv]: [usize; 2],
    [w, h]: [usize; 2],
    face_base: u32,
    key: u8,
) -> Option<[u32; QUAD_WORDS]> {
    let [x, y, z] = quad_anchor(face, n, gu, gv);
    let mut words = [0u32; QUAD_WORDS];
    QUAD_DROP.set(&mut words, Value::new(u32::from(drop_of(key)))?);
    QUAD_FLUID.set(&mut words, (key & FLUID_KEY != 0).into());
    QUAD_X.set(&mut words, Value::new(x as u32)?);
    QUAD_Y.set(&mut words, Value::new(y as u32)?);
    QUAD_Z.set(&mut words, Value::new(z as u32)?);
    QUAD_FACE.set(&mut words, Value::new(face as u32)?);
    QUAD_W.set(&mut words, Value::new(w as u32 - 1)?);
    QUAD_H.set(&mut words, Value::new(h as u32 - 1)?);
    QUAD_FACE_BASE.set(&mut words, Value::new(face_base)?);
    Some(words)
}

#[cfg(test)]
mod tests {
    use super::{pack_quad, quad_anchor};
    use crate::Scratch;
    use crate::section_mesh::{mesh_world, one_section_world};
    use mcrs_minecraft_mesh_block::block::BlockInfo;
    use mcrs_minecraft_mesh_block::cube_face::CubeFace;
    use mcrs_minecraft_mesh_format::pack::{
        FACE_SPRITE, QUAD_FACE, QUAD_FACE_BASE, QUAD_H, QUAD_W, QUAD_X, QUAD_Y, QUAD_Z,
    };
    use mcrs_minecraft_mesh_format::pass::Pass;

    #[test]
    fn the_face_runs_of_a_batch_tile_it_exactly() {
        const TEST_BLOCK: u16 = 37;
        let world = one_section_world(|_, _, _| TEST_BLOCK);
        let mut blocks: Vec<BlockInfo> = (0..=TEST_BLOCK).map(|_| BlockInfo::default()).collect();
        blocks[TEST_BLOCK as usize].cube = Some(
            [CubeFace {
                sprite: 263,
                pass: Pass::Solid as u8,
                tint: mcrs_minecraft_mesh_format::tint::Tint::None,
                emission: 0,
                uv: mcrs_minecraft_mesh_block::uv_orientation::UvOrientation::default(),
            }; 6],
        );
        blocks[TEST_BLOCK as usize].occludes = true;

        let mut scratch = Scratch::new();
        let batch = mesh_world(&world, &blocks, &[[0, 0, 0]], &mut scratch);
        let mut runs: Vec<(u64, u64)> = batch
            .greedy
            .iter()
            .enumerate()
            .map(|(index, quad)| {
                let slot = batch.quad_section[index] as usize;
                (
                    u64::from(batch.face_base[slot])
                        + QUAD_FACE_BASE.get(u64::from(quad[QUAD_FACE_BASE.word as usize])),
                    (QUAD_W.get(u64::from(quad[QUAD_W.word as usize])) + 1)
                        * (QUAD_H.get(u64::from(quad[QUAD_H.word as usize])) + 1),
                )
            })
            .collect();
        runs.sort_unstable();
        let mut at = 0u64;
        for (base, len) in runs {
            assert_eq!(
                base, at,
                "a face run does not start where the last one ended"
            );
            at += len;
        }
        assert_eq!(
            at as usize,
            batch.faces.len(),
            "the runs leave the buffer uncovered"
        );
        for attr in &batch.faces {
            assert_eq!(
                FACE_SPRITE.get(u64::from(attr[FACE_SPRITE.word as usize])),
                263,
                "sprite"
            );
        }
        let quads = batch.greedy.len();
        assert_eq!(
            quads, 6,
            "a lone solid section is six merged faces, one per side"
        );
    }

    #[test]
    fn a_packed_quad_round_trips_every_field() {
        let words = pack_quad(3, 9, [3, 7], [12, 16], 24_575, 0).expect("every value fits");
        let anchor = quad_anchor(3, 9, 3, 7);
        assert_eq!(
            QUAD_X.get(u64::from(words[QUAD_X.word as usize])),
            anchor[0] as u64,
            "x"
        );
        assert_eq!(
            QUAD_Y.get(u64::from(words[QUAD_Y.word as usize])),
            anchor[1] as u64,
            "y"
        );
        assert_eq!(
            QUAD_Z.get(u64::from(words[QUAD_Z.word as usize])),
            anchor[2] as u64,
            "z"
        );
        assert_eq!(
            QUAD_FACE.get(u64::from(words[QUAD_FACE.word as usize])),
            3,
            "face"
        );
        assert_eq!(
            QUAD_W.get(u64::from(words[QUAD_W.word as usize])) + 1,
            12,
            "w"
        );
        assert_eq!(
            QUAD_H.get(u64::from(words[QUAD_H.word as usize])) + 1,
            16,
            "h"
        );
        assert_eq!(
            QUAD_FACE_BASE.get(u64::from(words[QUAD_FACE_BASE.word as usize])),
            24_575,
            "face base"
        );
    }
}
