use bevy::prelude::*;
use glam::{DVec3, IVec3, Vec3};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{ClientEntity, Motion};

const BOLT_SEGMENTS: usize = 8;
const SEGMENT_HEIGHT: f32 = 16.0;
const MAX_ACTIVE_BOLTS: usize = 16;
const DEFAULT_BOLT_LIFETIME_SECS: f32 = 0.48;
const FLASH_DURATION_SECS: f32 = 0.48;
const LAYER_COUNT: usize = 3;

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LightningVertex {
    pub block: [i32; 3],
    pub offset: [f32; 3],
    pub color: [f32; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct LightningBoltState {
    pub origin: DVec3,
    pub seed: u64,
    pub age_secs: f32,
    pub lifetime_secs: f32,
}

#[derive(Resource, Clone, Debug, Default)]
pub struct LightningState {
    pub bolts: Vec<LightningBoltState>,
    pub flash_intensity: f32,
    flash_age_secs: f32,
}

impl LightningState {
    pub fn spawn_bolt(&mut self, origin: DVec3, seed: u64) {
        if !origin.is_finite() {
            return;
        }
        if self.bolts.len() >= MAX_ACTIVE_BOLTS {
            self.bolts.drain(..1);
        }
        self.bolts.push(LightningBoltState {
            origin,
            seed,
            age_secs: 0.0,
            lifetime_secs: DEFAULT_BOLT_LIFETIME_SECS,
        });
        self.flash_age_secs = 0.0;
        self.flash_intensity = lightning_flash_envelope(0.0);
    }

    pub fn advance(&mut self, dt_secs: f32) {
        if !dt_secs.is_finite() || dt_secs <= 0.0 {
            return;
        }
        let dt = dt_secs.min(0.1);
        self.bolts.retain_mut(|bolt| {
            bolt.age_secs += dt;
            bolt.age_secs < bolt.lifetime_secs
        });
        if self.flash_intensity > 0.0 || self.flash_age_secs < FLASH_DURATION_SECS {
            self.flash_age_secs += dt;
            self.flash_intensity = lightning_flash_envelope(self.flash_age_secs);
        }
    }

    pub fn clear(&mut self) {
        self.bolts.clear();
        self.flash_intensity = 0.0;
        self.flash_age_secs = FLASH_DURATION_SECS;
    }
}

#[must_use]
pub fn lightning_flash_envelope(age_secs: f32) -> f32 {
    if !age_secs.is_finite() || age_secs < 0.0 || age_secs >= FLASH_DURATION_SECS {
        return 0.0;
    }
    if age_secs < 0.065 {
        1.0 - (age_secs / 0.065) * 0.22
    } else if age_secs < 0.105 {
        let t = (age_secs - 0.065) / 0.04;
        0.78 - 0.56 * t
    } else if age_secs < 0.175 {
        let t = (age_secs - 0.105) / 0.07;
        0.22 + 0.72 * (t * core::f32::consts::PI).sin().max(0.0)
    } else {
        let t = (age_secs - 0.175) / 0.305;
        0.58 * (1.0 - t) * (1.0 - t)
    }
}

#[must_use]
pub fn build_lightning_vertices(
    bolts: &[LightningBoltState],
    _origin_section: IVec3,
) -> Vec<LightningVertex> {
    let mut vertices = Vec::new();
    for bolt in bolts {
        let fade = lightning_flash_envelope(bolt.age_secs).max(0.15);
        let flicker_step = (bolt.age_secs * 16.0) as u64;
        let base_block = IVec3::new(
            bolt.origin.x.floor() as i32,
            bolt.origin.y.floor() as i32,
            bolt.origin.z.floor() as i32,
        );
        let base_offset = Vec3::new(
            (bolt.origin.x - f64::from(base_block.x)) as f32,
            (bolt.origin.y - f64::from(base_block.y)) as f32,
            (bolt.origin.z - f64::from(base_block.z)) as f32,
        );
        let trunk = build_trunk_points(bolt.seed ^ flicker_step.wrapping_mul(0x9e37_79b9));
        emit_bolt_chain(&trunk, base_block, base_offset, 1.0, fade, &mut vertices);

        for branch_idx in 0..2u64 {
            let branch_seed =
                bolt.seed ^ (branch_idx + 1).wrapping_mul(0x517c_c1b7_2722_0a95) ^ flicker_step;
            let start_seg = 2 + (next_u32(branch_seed, 0) as usize % 4);
            let Some(&start_pt) = trunk.get(start_seg) else {
                continue;
            };
            let branch = build_branch_points(start_pt, branch_seed);
            emit_bolt_chain(
                &branch,
                base_block,
                base_offset,
                0.55,
                fade * 0.85,
                &mut vertices,
            );
        }
    }
    vertices
}

fn build_trunk_points(seed: u64) -> [Vec3; BOLT_SEGMENTS + 1] {
    let mut points = [Vec3::ZERO; BOLT_SEGMENTS + 1];
    let mut x = 0.0_f32;
    let mut z = 0.0_f32;
    for (seg, slot) in points.iter_mut().enumerate().skip(1) {
        let h_idx = seg as u32;
        x += (signed_unit(seed, h_idx * 2) * 3.5).clamp(-6.0, 6.0);
        z += (signed_unit(seed, h_idx * 2 + 1) * 3.5).clamp(-6.0, 6.0);
        *slot = Vec3::new(x, seg as f32 * SEGMENT_HEIGHT, z);
    }
    points
}

fn build_branch_points(start: Vec3, seed: u64) -> [Vec3; 4] {
    let mut points = [start; 4];
    let dir_x = signed_unit(seed, 1) * 5.0;
    let dir_z = signed_unit(seed, 2) * 5.0;
    let mut cur = start;
    for (step, slot) in points.iter_mut().enumerate().skip(1) {
        let idx = step as u32;
        cur.x += dir_x + signed_unit(seed, idx * 3 + 4) * 2.2;
        cur.y -= SEGMENT_HEIGHT * 0.72;
        cur.z += dir_z + signed_unit(seed, idx * 3 + 5) * 2.2;
        *slot = cur;
    }
    points
}

fn emit_bolt_chain(
    points: &[Vec3],
    base_block: IVec3,
    base_offset: Vec3,
    width_scale: f32,
    fade: f32,
    out: &mut Vec<LightningVertex>,
) {
    let layers: [(f32, [f32; 4]); LAYER_COUNT] = [
        (0.14 * width_scale, [0.95, 0.96, 1.0, 0.92 * fade]),
        (0.28 * width_scale, [0.58, 0.62, 0.92, 0.42 * fade]),
        (0.46 * width_scale, [0.42, 0.45, 0.75, 0.20 * fade]),
    ];
    for (radius, color) in layers {
        for window in points.windows(2) {
            let [a, b] = window else {
                continue;
            };
            push_prism(
                base_block,
                base_offset + *a,
                base_offset + *b,
                radius,
                color,
                out,
            );
        }
    }
}

fn push_prism(
    block: IVec3,
    a: Vec3,
    b: Vec3,
    radius: f32,
    color: [f32; 4],
    out: &mut Vec<LightningVertex>,
) {
    let corners = [
        Vec3::new(-radius, 0.0, -radius),
        Vec3::new(radius, 0.0, -radius),
        Vec3::new(radius, 0.0, radius),
        Vec3::new(-radius, 0.0, radius),
    ];
    let block_arr = block.to_array();
    for face in 0..4usize {
        let next = (face + 1) & 3;
        let (Some(&c0), Some(&c1)) = (corners.get(face), corners.get(next)) else {
            continue;
        };
        let v0 = LightningVertex {
            block: block_arr,
            offset: (a + c0).to_array(),
            color,
        };
        let v1 = LightningVertex {
            block: block_arr,
            offset: (a + c1).to_array(),
            color,
        };
        let v2 = LightningVertex {
            block: block_arr,
            offset: (b + c1).to_array(),
            color,
        };
        let v3 = LightningVertex {
            block: block_arr,
            offset: (b + c0).to_array(),
            color,
        };
        out.extend_from_slice(&[v0, v1, v2, v0, v2, v3]);
    }
}

fn next_u32(seed: u64, salt: u32) -> u32 {
    let mut x = seed ^ u64::from(salt).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (x ^ (x >> 31)) as u32
}

fn signed_unit(seed: u64, salt: u32) -> f32 {
    let unit = (next_u32(seed, salt) & 0xFFFF) as f32 / 65535.0;
    unit * 2.0 - 1.0
}

pub(crate) fn track_lightning_entities(
    added: Query<(&ClientEntity, &Motion), Added<ClientEntity>>,
    mut state: ResMut<LightningState>,
) {
    for (client, motion) in &added {
        if client.kind == EntityType::LightningBolt {
            let seed = (client.uuid.as_u128() as u64) ^ ((client.uuid.as_u128() >> 64) as u64);
            state.spawn_bolt(motion.current.position, seed);
        }
    }
}

pub(crate) fn tick_lightning(time: Option<Res<Time>>, mut state: ResMut<LightningState>) {
    if let Some(time) = time {
        state.advance(time.delta_secs());
    }
}
