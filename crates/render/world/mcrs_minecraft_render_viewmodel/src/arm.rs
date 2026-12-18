use glam::{Mat3, Mat4, Vec3};

use crate::mesh::ArmVertex;

const SKIN_SIZE: f32 = 64.0;
const PIXEL: f32 = 1.0 / 16.0;
const ARM_HEIGHT_PX: f32 = 12.0;
const ARM_DEPTH_PX: f32 = 4.0;
const SLEEVE_INFLATE_PX: f32 = 0.25;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ArmModel {
    #[default]
    Wide,
    Slim,
}

impl ArmModel {
    #[must_use]
    pub const fn width_px(self) -> f32 {
        match self {
            Self::Wide => 4.0,
            Self::Slim => 3.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HandSide {
    #[default]
    Right,
    Left,
}

impl HandSide {
    #[must_use]
    pub const fn sign(self) -> f32 {
        match self {
            Self::Right => 1.0,
            Self::Left => -1.0,
        }
    }

    const fn inner_uv(self) -> [f32; 2] {
        match self {
            Self::Right => [40.0, 16.0],
            Self::Left => [32.0, 48.0],
        }
    }

    const fn sleeve_uv(self) -> [f32; 2] {
        match self {
            Self::Right => [40.0, 32.0],
            Self::Left => [48.0, 48.0],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArmBuildInput {
    pub model: ArmModel,
    pub side: HandSide,
    pub transform: Mat4,
    pub include_sleeve: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArmMesh {
    pub inner_vertices: Vec<ArmVertex>,
    pub sleeve_vertices: Vec<ArmVertex>,
}

#[must_use]
pub fn build_arm_mesh(input: ArmBuildInput) -> ArmMesh {
    let width_px = input.model.width_px();
    let half_w = width_px * 0.5 * PIXEL;
    let half_d = ARM_DEPTH_PX * 0.5 * PIXEL;
    let height = ARM_HEIGHT_PX * PIXEL;
    let lo = Vec3::new(-half_w, -height, -half_d);
    let hi = Vec3::new(half_w, 0.0, half_d);

    let mut inner_vertices = Vec::with_capacity(36);
    push_skin_box(
        lo,
        hi,
        input.side.inner_uv(),
        [width_px, ARM_HEIGHT_PX, ARM_DEPTH_PX],
        input.transform,
        &mut inner_vertices,
    );

    let mut sleeve_vertices = Vec::new();
    if input.include_sleeve {
        sleeve_vertices.reserve(36);
        let inflate = Vec3::splat(SLEEVE_INFLATE_PX * PIXEL);
        push_skin_box(
            lo - inflate,
            hi + inflate,
            input.side.sleeve_uv(),
            [width_px, ARM_HEIGHT_PX, ARM_DEPTH_PX],
            input.transform,
            &mut sleeve_vertices,
        );
    }

    ArmMesh {
        inner_vertices,
        sleeve_vertices,
    }
}

fn push_skin_box(
    lo: Vec3,
    hi: Vec3,
    uv_origin: [f32; 2],
    size_px: [f32; 3],
    transform: Mat4,
    out: &mut Vec<ArmVertex>,
) {
    let [u, v] = uv_origin;
    let [w, h, d] = size_px;
    let normals = Mat3::from_mat4(transform).inverse().transpose();
    let mirrored = transform.determinant() < 0.0;

    let faces: [([Vec3; 4], Vec3, [f32; 4]); 6] = [
        (
            [
                Vec3::new(hi.x, hi.y, hi.z),
                Vec3::new(hi.x, lo.y, hi.z),
                Vec3::new(hi.x, lo.y, lo.z),
                Vec3::new(hi.x, hi.y, lo.z),
            ],
            Vec3::X,
            [u, v + d, u + d, v + d + h],
        ),
        (
            [
                Vec3::new(hi.x, hi.y, lo.z),
                Vec3::new(hi.x, lo.y, lo.z),
                Vec3::new(lo.x, lo.y, lo.z),
                Vec3::new(lo.x, hi.y, lo.z),
            ],
            Vec3::NEG_Z,
            [u + d, v + d, u + d + w, v + d + h],
        ),
        (
            [
                Vec3::new(lo.x, hi.y, lo.z),
                Vec3::new(lo.x, lo.y, lo.z),
                Vec3::new(lo.x, lo.y, hi.z),
                Vec3::new(lo.x, hi.y, hi.z),
            ],
            Vec3::NEG_X,
            [u + d + w, v + d, u + 2.0 * d + w, v + d + h],
        ),
        (
            [
                Vec3::new(lo.x, hi.y, hi.z),
                Vec3::new(lo.x, lo.y, hi.z),
                Vec3::new(hi.x, lo.y, hi.z),
                Vec3::new(hi.x, hi.y, hi.z),
            ],
            Vec3::Z,
            [u + 2.0 * d + w, v + d, u + 2.0 * d + 2.0 * w, v + d + h],
        ),
        (
            [
                Vec3::new(lo.x, hi.y, lo.z),
                Vec3::new(lo.x, hi.y, hi.z),
                Vec3::new(hi.x, hi.y, hi.z),
                Vec3::new(hi.x, hi.y, lo.z),
            ],
            Vec3::Y,
            [u + d, v, u + d + w, v + d],
        ),
        (
            [
                Vec3::new(lo.x, lo.y, hi.z),
                Vec3::new(lo.x, lo.y, lo.z),
                Vec3::new(hi.x, lo.y, lo.z),
                Vec3::new(hi.x, lo.y, hi.z),
            ],
            Vec3::NEG_Y,
            [u + d + w, v, u + d + 2.0 * w, v + d],
        ),
    ];

    for (corners, local_normal, [u0, v0, u1, v1]) in faces {
        let normal = (normals * local_normal).normalize_or(local_normal);
        let uvs = [
            [u0 / SKIN_SIZE, v0 / SKIN_SIZE],
            [u0 / SKIN_SIZE, v1 / SKIN_SIZE],
            [u1 / SKIN_SIZE, v1 / SKIN_SIZE],
            [u1 / SKIN_SIZE, v0 / SKIN_SIZE],
        ];
        let mut vertices = [ArmVertex::default(); 4];
        for (slot, (corner, uv)) in vertices.iter_mut().zip(corners.into_iter().zip(uvs)) {
            *slot = ArmVertex {
                pos: transform.transform_point3(corner).to_array(),
                normal: normal.to_array(),
                uv,
            };
        }
        if mirrored {
            vertices.reverse();
        }
        let [a, b, c, d] = vertices;
        out.extend([a, b, c, a, c, d]);
    }
}
