use mcrs_minecraft_mesh_block::block::face_axes;
use mcrs_minecraft_mesh_format::pack::{
    BOUNDS_HI_X, BOUNDS_HI_Y, BOUNDS_HI_Z, BOUNDS_LO_X, BOUNDS_LO_Y, BOUNDS_LO_Z, Field,
    GROUP_QUADS, MODEL_OVERHANG, MODEL_STEPS, MODEL_X, MODEL_Y, MODEL_Z, QUAD_DROP, QUAD_FACE,
    QUAD_FLUID, QUAD_H, QUAD_W, QUAD_WORDS, QUAD_X, QUAD_Y, QUAD_Z, Value,
};
use mcrs_minecraft_mesh_format::pass::Pass;
use mcrs_minecraft_mesh_format::{DrawKind, Group, QuadFormat};

pub(crate) const WORDS_PER_QUAD: usize = 3 * 4;

pub(crate) struct PendingGroup {
    pub(crate) kind: DrawKind,
    pub(crate) group: Group,
}

#[inline]
pub(crate) fn axis_mut<T>(point: &mut [T; 3], axis: u8) -> &mut T {
    let [x, y, z] = point;
    match axis {
        0 => x,
        1 => y,
        _ => z,
    }
}

pub(crate) struct Sink {
    pub(crate) greedy: Vec<[u32; QUAD_WORDS]>,
    pub(crate) models: Vec<u32>,
    pub(crate) groups: Vec<PendingGroup>,
    pub(crate) slot: u32,
}

impl Sink {
    fn group(
        &mut self,
        kind: DrawKind,
        face: u64,
        quad_base: usize,
        quad_count: usize,
        bounds: u32,
    ) {
        self.groups.push(PendingGroup {
            kind,
            group: Group {
                quad_base: quad_base as u32,
                quad_count: quad_count as u32,
                section: self.slot,
                face: face as u32,
                bounds,
            },
        });
    }

    pub(crate) fn greedy(&mut self, pass: Pass, face: u64, quads: &[[u32; QUAD_WORDS]]) {
        let kind = DrawKind::new(pass, QuadFormat::Greedy);
        for run in quads.chunks(GROUP_QUADS) {
            let base = self.greedy.len();
            let mut bounds = Bounds::EMPTY;
            for quad in run {
                bounds.cover_greedy(quad[0]);
            }
            self.group(kind, face, base, run.len(), bounds.pack());
            self.greedy.extend_from_slice(run);
        }
    }

    pub(crate) fn model(&mut self, pass: Pass, face: u64, verts: &[u32]) {
        let kind = DrawKind::new(pass, QuadFormat::Model);
        for run in verts.chunks(GROUP_QUADS * WORDS_PER_QUAD) {
            let base = self.models.len() / WORDS_PER_QUAD;
            let mut bounds = Bounds::EMPTY;
            for vertex in run.chunks(WORDS_PER_QUAD / 4) {
                bounds.cover_model(vertex);
            }
            self.group(kind, face, base, run.len() / WORDS_PER_QUAD, bounds.pack());
            self.models.extend_from_slice(run);
        }
    }
}

struct Bounds {
    lo: [f32; 3],
    hi: [f32; 3],
}

impl Bounds {
    const EMPTY: Self = Self {
        lo: [f32::MAX; 3],
        hi: [f32::MIN; 3],
    };

    fn cover(&mut self, point: [f32; 3]) {
        for ((lo, hi), at) in self.lo.iter_mut().zip(&mut self.hi).zip(point) {
            *lo = lo.min(at);
            *hi = hi.max(at);
        }
    }

    fn cover_greedy(&mut self, word: u32) {
        let word = u64::from(word);
        let corner = [QUAD_X, QUAD_Y, QUAD_Z].map(|field| field.get(word) as f32);
        let [normal, _, u_axis, u_positive, v_axis, v_positive] =
            face_axes(QUAD_FACE.get(word) as usize);
        let along = |axis: u8, positive: u8, last: u64| {
            let size = (last + 1) as f32;
            let mut step = [0.0; 3];
            *axis_mut(&mut step, axis) = if positive == 1 { size } else { -size };
            step
        };
        let u = along(u_axis, u_positive, QUAD_W.get(word));
        let v = along(v_axis, v_positive, QUAD_H.get(word));
        let mut far = corner;
        for ((at, u), v) in far.iter_mut().zip(u).zip(v) {
            *at = *at + u + v;
        }
        self.cover(corner);
        self.cover(far);
        if QUAD_DROP.get(word) != 0 || QUAD_FLUID.get(word) != 0 {
            let mut below = corner;
            *axis_mut(&mut below, normal) -= 1.0;
            let mut above = corner;
            *axis_mut(&mut above, normal) += 1.0;
            self.cover(below);
            self.cover(above);
        }
    }

    fn cover_model(&mut self, vertex: &[u32]) {
        self.cover([MODEL_X, MODEL_Y, MODEL_Z].map(|field| {
            let word = vertex.get(field.word as usize).copied().unwrap_or(0);
            field.get(u64::from(word)) as f32 / MODEL_STEPS - MODEL_OVERHANG
        }));
    }

    fn pack(&self) -> u32 {
        let field = |field: Field<5>, value: f32| {
            field.pack(Value::saturating((value + MODEL_OVERHANG).max(0.0) as u32))
        };
        field(BOUNDS_LO_X, self.lo[0].floor())
            | field(BOUNDS_LO_Y, self.lo[1].floor())
            | field(BOUNDS_LO_Z, self.lo[2].floor())
            | field(BOUNDS_HI_X, self.hi[0].ceil())
            | field(BOUNDS_HI_Y, self.hi[1].ceil())
            | field(BOUNDS_HI_Z, self.hi[2].ceil())
    }
}
