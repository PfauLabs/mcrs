use glam::Vec3;
use mcrs_minecraft_item_model::item_model_asset::{HeadKind, SpecialModel};

use crate::state::HeldMapMode;

const PX: f32 = 1.0 / 16.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpecialQuad {
    pub positions: [Vec3; 4],
    pub normal: Vec3,
    pub color: [f32; 4],
}

fn push_box(out: &mut Vec<SpecialQuad>, min_px: [f32; 3], max_px: [f32; 3], color: [f32; 4]) {
    let lo = Vec3::from_array(min_px) * PX;
    let hi = Vec3::from_array(max_px) * PX;
    let faces = [
        (
            [
                Vec3::new(hi.x, hi.y, hi.z),
                Vec3::new(hi.x, lo.y, hi.z),
                Vec3::new(hi.x, lo.y, lo.z),
                Vec3::new(hi.x, hi.y, lo.z),
            ],
            Vec3::X,
        ),
        (
            [
                Vec3::new(lo.x, hi.y, lo.z),
                Vec3::new(lo.x, lo.y, lo.z),
                Vec3::new(lo.x, lo.y, hi.z),
                Vec3::new(lo.x, hi.y, hi.z),
            ],
            Vec3::NEG_X,
        ),
        (
            [
                Vec3::new(lo.x, hi.y, lo.z),
                Vec3::new(lo.x, hi.y, hi.z),
                Vec3::new(hi.x, hi.y, hi.z),
                Vec3::new(hi.x, hi.y, lo.z),
            ],
            Vec3::Y,
        ),
        (
            [
                Vec3::new(lo.x, lo.y, hi.z),
                Vec3::new(lo.x, lo.y, lo.z),
                Vec3::new(hi.x, lo.y, lo.z),
                Vec3::new(hi.x, lo.y, hi.z),
            ],
            Vec3::NEG_Y,
        ),
        (
            [
                Vec3::new(lo.x, hi.y, hi.z),
                Vec3::new(lo.x, lo.y, hi.z),
                Vec3::new(hi.x, lo.y, hi.z),
                Vec3::new(hi.x, hi.y, hi.z),
            ],
            Vec3::Z,
        ),
        (
            [
                Vec3::new(hi.x, hi.y, lo.z),
                Vec3::new(hi.x, lo.y, lo.z),
                Vec3::new(lo.x, lo.y, lo.z),
                Vec3::new(lo.x, hi.y, lo.z),
            ],
            Vec3::NEG_Z,
        ),
    ];
    for (positions, normal) in faces {
        out.push(SpecialQuad {
            positions,
            normal,
            color,
        });
    }
}

fn push_shield_quads(out: &mut Vec<SpecialQuad>) {
    let wood = [0.62, 0.45, 0.25, 1.0];
    let plank = [0.54, 0.38, 0.20, 1.0];
    let iron = [0.74, 0.76, 0.79, 1.0];
    let handle = [0.48, 0.33, 0.18, 1.0];

    push_box(out, [-6.0, -11.0, -2.0], [6.0, 11.0, -1.0], wood);
    push_box(out, [-2.5, -10.5, -2.08], [-1.8, 10.5, -0.92], plank);
    push_box(out, [1.8, -10.5, -2.08], [2.5, 10.5, -0.92], plank);

    push_box(out, [-6.2, -11.2, -2.12], [6.2, -9.5, -0.88], iron);
    push_box(out, [-6.2, 9.5, -2.12], [6.2, 11.2, -0.88], iron);
    push_box(out, [-6.2, -9.5, -2.12], [-4.8, 9.5, -0.88], iron);
    push_box(out, [4.8, -9.5, -2.12], [6.2, 9.5, -0.88], iron);

    push_box(out, [-1.5, -1.5, -2.2], [1.5, 1.5, -1.95], iron);
    push_box(out, [-1.0, -3.0, -1.0], [1.0, 3.0, 5.0], handle);
}

fn push_trident_quads(out: &mut Vec<SpecialQuad>) {
    let pole = [0.30, 0.66, 0.60, 1.0];
    let guard = [0.21, 0.49, 0.45, 1.0];
    let tip = [0.46, 0.85, 0.78, 1.0];

    push_box(out, [-0.5, 2.0, -0.5], [0.5, 27.0, 0.5], pole);
    push_box(out, [-1.5, 0.0, -0.5], [1.5, 2.0, 0.5], guard);
    push_box(out, [-2.5, -3.0, -0.5], [-1.5, 1.0, 0.5], tip);
    push_box(out, [-0.5, -4.0, -0.5], [0.5, 0.0, 0.5], tip);
    push_box(out, [1.5, -3.0, -0.5], [2.5, 1.0, 0.5], tip);
}

fn chest_palette(texture: &str) -> ([f32; 4], [f32; 4], [f32; 4]) {
    if texture.contains("ender") {
        (
            [0.10, 0.18, 0.21, 1.0],
            [0.14, 0.24, 0.27, 1.0],
            [0.34, 0.84, 0.75, 1.0],
        )
    } else if texture.contains("trapped") {
        (
            [0.64, 0.42, 0.18, 1.0],
            [0.54, 0.34, 0.14, 1.0],
            [0.85, 0.24, 0.18, 1.0],
        )
    } else if texture.contains("copper") {
        (
            [0.75, 0.43, 0.31, 1.0],
            [0.64, 0.36, 0.25, 1.0],
            [0.40, 0.68, 0.58, 1.0],
        )
    } else {
        (
            [0.62, 0.42, 0.18, 1.0],
            [0.55, 0.36, 0.15, 1.0],
            [0.82, 0.80, 0.74, 1.0],
        )
    }
}

fn push_chest_quads(texture: &str, openness: f32, out: &mut Vec<SpecialQuad>) {
    let (body, lid, latch) = chest_palette(texture);
    let lift = openness.clamp(0.0, 1.0) * 3.0;
    push_box(out, [1.0, 0.0, 1.0], [15.0, 10.0, 15.0], body);
    push_box(out, [1.0, 9.5 + lift, 1.0], [15.0, 14.0 + lift, 15.0], lid);
    push_box(
        out,
        [7.0, 7.0 + lift * 0.5, 0.0],
        [9.0, 11.0 + lift * 0.5, 1.2],
        latch,
    );
}

fn shulker_color(texture: &str) -> [f32; 4] {
    let palette = [
        ("white", [0.92, 0.93, 0.94, 1.0]),
        ("orange", [0.92, 0.47, 0.12, 1.0]),
        ("magenta", [0.76, 0.30, 0.72, 1.0]),
        ("light_blue", [0.36, 0.70, 0.88, 1.0]),
        ("yellow", [0.95, 0.82, 0.20, 1.0]),
        ("lime", [0.46, 0.78, 0.18, 1.0]),
        ("pink", [0.93, 0.55, 0.68, 1.0]),
        ("light_gray", [0.62, 0.63, 0.62, 1.0]),
        ("gray", [0.32, 0.35, 0.37, 1.0]),
        ("cyan", [0.14, 0.58, 0.62, 1.0]),
        ("purple", [0.58, 0.40, 0.58, 1.0]),
        ("blue", [0.22, 0.30, 0.68, 1.0]),
        ("brown", [0.48, 0.31, 0.19, 1.0]),
        ("green", [0.33, 0.48, 0.18, 1.0]),
        ("red", [0.68, 0.18, 0.16, 1.0]),
        ("black", [0.14, 0.14, 0.17, 1.0]),
    ];
    for (name, color) in palette {
        if texture.contains(name) {
            return color;
        }
    }
    [0.58, 0.40, 0.58, 1.0]
}

fn push_shulker_quads(texture: &str, openness: f32, out: &mut Vec<SpecialQuad>) {
    let shell = shulker_color(texture);
    let trim = [shell[0] * 0.82, shell[1] * 0.82, shell[2] * 0.82, 1.0];
    let lift = openness.clamp(0.0, 1.0) * 4.0;
    push_box(out, [0.0, 0.0, 0.0], [16.0, 8.0, 16.0], trim);
    push_box(
        out,
        [0.0, 4.0 + lift, 0.0],
        [16.0, 16.0 + lift, 16.0],
        shell,
    );
}

fn push_head_quads(kind: HeadKind, out: &mut Vec<SpecialQuad>) {
    let (base, detail) = match kind {
        HeadKind::Skeleton => ([0.84, 0.84, 0.82, 1.0], [0.25, 0.25, 0.25, 1.0]),
        HeadKind::WitherSkeleton => ([0.24, 0.24, 0.26, 1.0], [0.08, 0.08, 0.09, 1.0]),
        HeadKind::Player => ([0.78, 0.58, 0.45, 1.0], [0.26, 0.17, 0.12, 1.0]),
        HeadKind::Zombie => ([0.34, 0.53, 0.28, 1.0], [0.14, 0.22, 0.11, 1.0]),
        HeadKind::Creeper => ([0.28, 0.68, 0.25, 1.0], [0.08, 0.08, 0.08, 1.0]),
        HeadKind::Piglin => ([0.88, 0.63, 0.52, 1.0], [0.55, 0.30, 0.26, 1.0]),
        HeadKind::Dragon => ([0.14, 0.13, 0.17, 1.0], [0.76, 0.26, 0.84, 1.0]),
    };
    push_box(out, [4.0, 0.0, 4.0], [12.0, 8.0, 12.0], base);
    push_box(out, [5.2, 4.2, 3.85], [6.8, 5.6, 4.05], detail);
    push_box(out, [9.2, 4.2, 3.85], [10.8, 5.6, 4.05], detail);
    push_box(out, [6.5, 1.8, 3.85], [9.5, 3.0, 4.05], detail);
    if kind == HeadKind::Dragon {
        push_box(out, [5.5, 0.5, 0.5], [10.5, 4.5, 4.0], base);
    }
}

pub fn append_special_model_quads(model: &SpecialModel, out: &mut Vec<SpecialQuad>) {
    match model {
        SpecialModel::Shield => push_shield_quads(out),
        SpecialModel::Trident => push_trident_quads(out),
        SpecialModel::Chest {
            texture, openness, ..
        } => push_chest_quads(texture.as_str(), *openness, out),
        SpecialModel::ShulkerBox { texture, openness } => {
            push_shulker_quads(texture.as_str(), *openness, out);
        }
        SpecialModel::Head { kind, .. } => push_head_quads(*kind, out),
        SpecialModel::PlayerHead => push_head_quads(HeadKind::Player, out),
        SpecialModel::DecoratedPot => {
            push_box(
                out,
                [1.0, 0.0, 1.0],
                [15.0, 14.0, 15.0],
                [0.62, 0.35, 0.24, 1.0],
            );
            push_box(
                out,
                [4.0, 14.0, 4.0],
                [12.0, 16.0, 12.0],
                [0.54, 0.29, 0.20, 1.0],
            );
        }
        SpecialModel::Banner { .. } => {
            push_box(
                out,
                [7.0, 0.0, 7.0],
                [9.0, 22.0, 9.0],
                [0.58, 0.42, 0.24, 1.0],
            );
            push_box(
                out,
                [2.0, 4.0, 6.2],
                [14.0, 21.0, 7.0],
                [0.92, 0.90, 0.86, 1.0],
            );
        }
        SpecialModel::Conduit => {
            push_box(
                out,
                [5.0, 5.0, 5.0],
                [11.0, 11.0, 11.0],
                [0.36, 0.78, 0.82, 1.0],
            );
        }
        SpecialModel::Bell => {
            push_box(
                out,
                [4.0, 2.0, 4.0],
                [12.0, 12.0, 12.0],
                [0.88, 0.74, 0.22, 1.0],
            );
        }
        SpecialModel::Book { .. } => {
            push_box(
                out,
                [3.0, 5.0, 2.0],
                [13.0, 9.0, 14.0],
                [0.52, 0.24, 0.16, 1.0],
            );
            push_box(
                out,
                [3.5, 5.5, 2.5],
                [12.5, 8.5, 13.5],
                [0.94, 0.90, 0.80, 1.0],
            );
        }
        SpecialModel::CopperGolemStatue { .. } => {
            push_box(
                out,
                [4.0, 0.0, 4.0],
                [12.0, 14.0, 12.0],
                [0.72, 0.44, 0.30, 1.0],
            );
        }
        SpecialModel::EndCube { .. } => {
            push_box(
                out,
                [2.0, 2.0, 2.0],
                [14.0, 14.0, 14.0],
                [0.08, 0.12, 0.18, 1.0],
            );
        }
    }
}

#[must_use]
pub fn build_special_model_quads(model: &SpecialModel) -> Vec<SpecialQuad> {
    let mut out = Vec::new();
    append_special_model_quads(model, &mut out);
    out
}

pub fn append_held_map_quads(_mode: HeldMapMode, out: &mut Vec<SpecialQuad>) {
    let border = [0.70, 0.58, 0.40, 1.0];
    let parchment = [0.85, 0.78, 0.62, 1.0];
    let plains = [0.56, 0.71, 0.36, 1.0];
    let water = [0.30, 0.48, 0.74, 1.0];
    let trail = [0.74, 0.64, 0.44, 1.0];

    push_box(out, [0.5, 0.5, 7.6], [15.5, 15.5, 8.4], border);
    push_box(out, [1.5, 1.5, 8.35], [14.5, 14.5, 8.52], parchment);
    push_box(out, [2.5, 5.5, 8.50], [9.5, 13.0, 8.60], plains);
    push_box(out, [9.5, 2.5, 8.50], [13.5, 10.5, 8.60], water);
    push_box(out, [3.0, 2.5, 8.50], [9.5, 5.5, 8.60], trail);
}

#[must_use]
pub fn build_held_map_quads(mode: HeldMapMode) -> Vec<SpecialQuad> {
    let mut out = Vec::with_capacity(30);
    append_held_map_quads(mode, &mut out);
    out
}
