use core::f32::consts::{PI, TAU};

use glam::{Mat4, Vec3, Vec4};

use crate::arm::HandSide;
use crate::state::ItemUsePose;

pub const VIEWMODEL_FOV_DEGREES: f32 = 70.0;
pub const SWING_TICKS: f32 = 6.0;
pub const EQUIP_RATE_PER_TICK: f32 = 0.4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewmodelAnimationState {
    pub main_swing_progress: f32,
    pub off_swing_progress: f32,
    pub main_equip_progress: f32,
    pub off_equip_progress: f32,
    pub walk_distance: f32,
    pub bob_strength: f32,
    pub view_bobbing: bool,
    pub sway_pitch: f32,
    pub sway_yaw: f32,
    pub main_use_pose: ItemUsePose,
    pub main_use_ticks: f32,
    pub off_use_pose: ItemUsePose,
    pub off_use_ticks: f32,
}

impl Default for ViewmodelAnimationState {
    fn default() -> Self {
        Self {
            main_swing_progress: 0.0,
            off_swing_progress: 0.0,
            main_equip_progress: 1.0,
            off_equip_progress: 1.0,
            walk_distance: 0.0,
            bob_strength: 0.0,
            view_bobbing: true,
            sway_pitch: 0.0,
            sway_yaw: 0.0,
            main_use_pose: ItemUsePose::None,
            main_use_ticks: 0.0,
            off_use_pose: ItemUsePose::None,
            off_use_ticks: 0.0,
        }
    }
}

#[must_use]
pub fn viewmodel_projection(aspect: f32) -> Mat4 {
    let fov_y = VIEWMODEL_FOV_DEGREES.to_radians();
    let f = 1.0 / (0.5 * fov_y).tan();
    let near = 0.05;
    Mat4::from_cols(
        Vec4::new(f / aspect.max(0.01), 0.0, 0.0, 0.0),
        Vec4::new(0.0, f, 0.0, 0.0),
        Vec4::new(0.0, 0.0, 0.0, -1.0),
        Vec4::new(0.0, 0.0, near, 0.0),
    )
}

#[must_use]
pub fn bare_arm_transform(side: HandSide, swing: f32, equip: f32) -> Mat4 {
    let sign = side.sign();
    let swing = swing.clamp(0.0, 1.0);
    let root = swing.sqrt();
    let equip_drop = 1.0 - equip.clamp(0.0, 1.0);

    let tx = sign * (-0.3 * (root * PI).sin() + 0.64);
    let ty = 0.4 * (root * TAU).sin() - 0.6 + equip_drop * -0.6;
    let tz = -0.4 * (swing * PI).sin() - 0.72;
    let swing_y = sign * (root * PI).sin() * 70.0;
    let swing_z = sign * (swing * swing * PI).sin() * -20.0;

    Mat4::from_translation(Vec3::new(tx, ty, tz))
        * Mat4::from_rotation_y((sign * 45.0).to_radians())
        * Mat4::from_rotation_y(swing_y.to_radians())
        * Mat4::from_rotation_z(swing_z.to_radians())
        * Mat4::from_translation(Vec3::new(sign * -1.0, 3.6, 3.5))
        * Mat4::from_rotation_z((sign * 120.0).to_radians())
        * Mat4::from_rotation_x(200.0_f32.to_radians())
        * Mat4::from_rotation_y((sign * -135.0).to_radians())
        * Mat4::from_translation(Vec3::new(sign * 5.6, 0.0, 0.0))
        * Mat4::from_translation(Vec3::new(sign * -5.0 / 16.0, 2.0 / 16.0, 0.0))
        * Mat4::from_rotation_z(sign * 0.1)
        * Mat4::from_translation(Vec3::new(sign * -1.0 / 16.0, -2.0 / 16.0, 0.0))
        * Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0))
}

#[must_use]
pub fn bare_arm_base_transform(side: HandSide) -> Mat4 {
    bare_arm_transform(side, 0.0, 1.0)
}

#[must_use]
pub fn held_item_base_transform(side: HandSide) -> Mat4 {
    let sign = side.sign();
    Mat4::from_translation(Vec3::new(sign * 0.56, -0.52, -0.72))
}

#[must_use]
pub fn bare_arm_swing_transform(progress: f32, side: HandSide) -> Mat4 {
    let progress = progress.clamp(0.0, 1.0);
    if progress <= 1e-6 || progress >= 1.0 - 1e-6 {
        return Mat4::IDENTITY;
    }
    let sign = side.sign();
    let root = progress.sqrt();
    let tx = -0.3 * (root * PI).sin() * sign;
    let ty = 0.4 * (root * TAU).sin();
    let tz = -0.4 * (progress * PI).sin();
    let ry = ((progress * progress * PI).sin() * -20.0 * sign).to_radians();
    let rz = ((root * PI).sin() * -20.0 * sign).to_radians();
    let rx = ((root * PI).sin() * -80.0).to_radians();
    Mat4::from_translation(Vec3::new(tx, ty, tz))
        * Mat4::from_rotation_y(ry)
        * Mat4::from_rotation_z(rz)
        * Mat4::from_rotation_x(rx)
}

#[must_use]
pub fn item_swing_transform(progress: f32, side: HandSide) -> Mat4 {
    let progress = progress.clamp(0.0, 1.0);
    if progress <= 1e-6 || progress >= 1.0 - 1e-6 {
        return Mat4::IDENTITY;
    }
    let sign = side.sign();
    let root = progress.sqrt();
    let tx = -0.4 * (root * PI).sin() * sign;
    let ty = 0.2 * (root * TAU).sin();
    let tz = -0.2 * (progress * PI).sin();
    let base_y = (sign * 45.0_f32).to_radians();
    let swing_y = ((progress * progress * PI).sin() * -20.0 * sign).to_radians();
    let swing_z = ((root * PI).sin() * -20.0 * sign).to_radians();
    let swing_x = ((root * PI).sin() * -80.0).to_radians();
    Mat4::from_translation(Vec3::new(tx, ty, tz))
        * Mat4::from_rotation_y(base_y + swing_y)
        * Mat4::from_rotation_z(swing_z)
        * Mat4::from_rotation_x(swing_x)
        * Mat4::from_rotation_y(-base_y)
}

#[must_use]
pub fn equip_offset(progress: f32) -> Vec3 {
    Vec3::new(0.0, (1.0 - progress.clamp(0.0, 1.0)) * -0.6, 0.0)
}

#[must_use]
pub fn walk_bob_transform(walk_distance: f32, bob_strength: f32, enabled: bool) -> Mat4 {
    if !enabled || bob_strength <= 1e-6 {
        return Mat4::IDENTITY;
    }
    let bob = bob_strength.clamp(0.0, 1.0);
    let phase = -walk_distance * PI;
    let tx = phase.sin() * bob * 0.5;
    let ty = -(phase.cos() * bob).abs();
    let rz = (phase.sin() * bob * 3.0).to_radians();
    let rx = (((phase - 0.2).cos() * bob).abs() * 5.0).to_radians();
    Mat4::from_translation(Vec3::new(tx, ty, 0.0))
        * Mat4::from_rotation_z(rz)
        * Mat4::from_rotation_x(rx)
}

#[must_use]
pub fn hand_sway_transform(sway_pitch_deg: f32, sway_yaw_deg: f32) -> Mat4 {
    if sway_pitch_deg.abs() <= 1e-6 && sway_yaw_deg.abs() <= 1e-6 {
        return Mat4::IDENTITY;
    }
    Mat4::from_rotation_x(sway_pitch_deg.to_radians())
        * Mat4::from_rotation_y(sway_yaw_deg.to_radians())
}

#[must_use]
pub fn use_item_transform(pose: ItemUsePose, use_ticks: f32, side: HandSide) -> Mat4 {
    let sign = side.sign();
    let ticks = use_ticks.max(0.0);
    match pose {
        ItemUsePose::None => Mat4::IDENTITY,
        ItemUsePose::Eat | ItemUsePose::Drink => {
            let raise = (ticks / 4.0).clamp(0.0, 1.0);
            let smooth = 1.0 - (1.0 - raise).powi(3);
            let chew = if ticks > 4.0 {
                (ticks * 1.4).cos() * 0.028
            } else {
                0.0
            };
            let tx = sign * -0.24 * smooth;
            let ty = 0.22 * smooth + chew;
            let tz = -0.06 * smooth;
            let ry = (sign * 10.0 * smooth).to_radians();
            let rx = (18.0 * smooth).to_radians();
            let rz = (sign * 25.0 * smooth).to_radians();
            Mat4::from_translation(Vec3::new(tx, ty, tz))
                * Mat4::from_rotation_y(ry)
                * Mat4::from_rotation_x(rx)
                * Mat4::from_rotation_z(rz)
        }
        ItemUsePose::Bow => {
            let pull = (ticks / 20.0).clamp(0.0, 1.0);
            let curve = ((pull * pull + pull * 2.0) / 3.0).min(1.0);
            let shake = if curve > 0.1 {
                ((ticks - 0.1) * 1.3).sin() * (curve - 0.1) * 0.004
            } else {
                0.0
            };
            let tx = sign * (-0.08 - 0.04 * curve);
            let ty = 0.04 * curve + shake;
            let tz = 0.12 * curve;
            Mat4::from_translation(Vec3::new(tx, ty, tz))
                * Mat4::from_rotation_y((sign * -18.0).to_radians())
                * Mat4::from_rotation_z((sign * -8.0).to_radians())
                * Mat4::from_scale(Vec3::new(1.0, 1.0, 1.0 + curve * 0.2))
        }
        ItemUsePose::Crossbow => {
            let charge = (ticks / 25.0).clamp(0.0, 1.0);
            let tx = sign * (-0.16 * charge);
            let ty = 0.05 * charge;
            let tz = 0.1 * charge;
            Mat4::from_translation(Vec3::new(tx, ty, tz))
                * Mat4::from_rotation_y((sign * -25.0 * charge).to_radians())
                * Mat4::from_rotation_x((-12.0 * charge).to_radians())
        }
        ItemUsePose::Block => {
            let tx = sign * -0.18;
            let ty = 0.06;
            let tz = 0.08;
            Mat4::from_translation(Vec3::new(tx, ty, tz))
                * Mat4::from_rotation_y((sign * 22.0_f32).to_radians())
                * Mat4::from_rotation_x((-8.0_f32).to_radians())
                * Mat4::from_rotation_z((sign * 10.0_f32).to_radians())
        }
        ItemUsePose::Trident => {
            let charge = (ticks / 10.0).clamp(0.0, 1.0);
            let shake = if charge >= 1.0 {
                (ticks * 1.8).sin() * 0.005
            } else {
                0.0
            };
            let tx = sign * (-0.1 * charge);
            let ty = 0.25 * charge + shake;
            let tz = 0.15 * charge;
            Mat4::from_translation(Vec3::new(tx, ty, tz))
                * Mat4::from_rotation_y((sign * -10.0 * charge).to_radians())
                * Mat4::from_rotation_x((-35.0 * charge).to_radians())
        }
    }
}

#[must_use]
pub fn map_two_hand_transform() -> Mat4 {
    Mat4::from_translation(Vec3::new(0.0, -0.34, -0.92))
        * Mat4::from_rotation_x((-18.0_f32).to_radians())
        * Mat4::from_scale(Vec3::splat(0.72))
        * Mat4::from_translation(Vec3::splat(-0.5))
}

#[must_use]
pub fn map_single_hand_transform(side: HandSide) -> Mat4 {
    let sign = side.sign();
    Mat4::from_translation(Vec3::new(sign * 0.42, -0.38, -0.82))
        * Mat4::from_rotation_y((sign * -14.0_f32).to_radians())
        * Mat4::from_rotation_x((-14.0_f32).to_radians())
        * Mat4::from_scale(Vec3::splat(0.55))
        * Mat4::from_translation(Vec3::splat(-0.5))
}
