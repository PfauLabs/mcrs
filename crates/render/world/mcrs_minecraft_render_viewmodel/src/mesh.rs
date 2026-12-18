use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4};
use mcrs_minecraft_item_model::item_quad::ItemQuad;

use crate::special_models::SpecialQuad;

const UNTINTED: u32 = 0xFFFF_FFFF;

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct ArmVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct ItemVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    pub sprite: u32,
    pub light: [f32; 2],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct SpecialVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
    pub light: [f32; 2],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct WorldItemVertex {
    pub block: [i32; 3],
    pub offset: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    pub sprite: u32,
    pub light: [f32; 2],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct WorldSpecialVertex {
    pub block: [i32; 3],
    pub offset: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
    pub light: [f32; 2],
}

fn tint_color(tint: Option<u32>, tints: &[u32]) -> [f32; 4] {
    let argb = tint
        .and_then(|index| usize::try_from(index).ok())
        .and_then(|index| tints.get(index).copied())
        .unwrap_or(UNTINTED);
    let channel = |shift: u32| ((argb >> shift) & 0xFF) as f32 / 255.0;
    [channel(16), channel(8), channel(0), channel(24)]
}

pub fn append_baked_item_vertices(
    quads: &[ItemQuad],
    tints: &[u32],
    transform: Mat4,
    light: [f32; 2],
    out: &mut Vec<ItemVertex>,
) {
    let normals = Mat3::from_mat4(transform).inverse().transpose();
    let mirrored = transform.determinant() < 0.0;
    out.reserve(quads.len() * 6);
    for quad in quads {
        let normal = (normals * quad.normal).normalize_or(quad.normal);
        let color = tint_color(quad.tint, tints);
        let sprite = u32::from(quad.sprite);
        let mut vertices = [ItemVertex::default(); 4];
        for (slot, (pos, uv)) in vertices
            .iter_mut()
            .zip(quad.positions.into_iter().zip(quad.uvs))
        {
            *slot = ItemVertex {
                pos: transform.transform_point3(pos).to_array(),
                normal: normal.to_array(),
                uv,
                color,
                sprite,
                light,
            };
        }
        if mirrored {
            vertices.reverse();
        }
        let [a, b, c, d] = vertices;
        out.extend([a, b, c, a, c, d]);
    }
}

pub fn append_special_vertices(
    quads: &[SpecialQuad],
    transform: Mat4,
    light: [f32; 2],
    out: &mut Vec<SpecialVertex>,
) {
    let normals = Mat3::from_mat4(transform).inverse().transpose();
    let mirrored = transform.determinant() < 0.0;
    out.reserve(quads.len() * 6);
    for quad in quads {
        let normal = (normals * quad.normal).normalize_or(quad.normal);
        let mut vertices = [SpecialVertex::default(); 4];
        for (slot, pos) in vertices.iter_mut().zip(quad.positions) {
            *slot = SpecialVertex {
                pos: transform.transform_point3(pos).to_array(),
                normal: normal.to_array(),
                color: quad.color,
                light,
            };
        }
        if mirrored {
            vertices.reverse();
        }
        let [a, b, c, d] = vertices;
        out.extend([a, b, c, a, c, d]);
    }
}

pub fn append_world_item_vertices(
    quads: &[ItemQuad],
    tints: &[u32],
    block: [i32; 3],
    transform: Mat4,
    light: [f32; 2],
    out: &mut Vec<WorldItemVertex>,
) {
    let normals = Mat3::from_mat4(transform).inverse().transpose();
    let mirrored = transform.determinant() < 0.0;
    out.reserve(quads.len() * 6);
    for quad in quads {
        let normal = (normals * quad.normal).normalize_or(quad.normal);
        let color = tint_color(quad.tint, tints);
        let sprite = u32::from(quad.sprite);
        let mut vertices = [WorldItemVertex::default(); 4];
        for (slot, (pos, uv)) in vertices
            .iter_mut()
            .zip(quad.positions.into_iter().zip(quad.uvs))
        {
            *slot = WorldItemVertex {
                block,
                offset: transform.transform_point3(pos).to_array(),
                normal: normal.to_array(),
                uv,
                color,
                sprite,
                light,
            };
        }
        if mirrored {
            vertices.reverse();
        }
        let [a, b, c, d] = vertices;
        out.extend([a, b, c, a, c, d]);
    }
}

pub fn append_world_special_vertices(
    quads: &[SpecialQuad],
    block: [i32; 3],
    transform: Mat4,
    light: [f32; 2],
    out: &mut Vec<WorldSpecialVertex>,
) {
    let normals = Mat3::from_mat4(transform).inverse().transpose();
    let mirrored = transform.determinant() < 0.0;
    out.reserve(quads.len() * 6);
    for quad in quads {
        let normal = (normals * quad.normal).normalize_or(quad.normal);
        let mut vertices = [WorldSpecialVertex::default(); 4];
        for (slot, pos) in vertices.iter_mut().zip(quad.positions) {
            *slot = WorldSpecialVertex {
                block,
                offset: transform.transform_point3(pos).to_array(),
                normal: normal.to_array(),
                color: quad.color,
                light,
            };
        }
        if mirrored {
            vertices.reverse();
        }
        let [a, b, c, d] = vertices;
        out.extend([a, b, c, a, c, d]);
    }
}
