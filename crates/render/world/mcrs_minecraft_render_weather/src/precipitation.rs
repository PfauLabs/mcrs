use glam::DVec3;

use crate::climate::{BiomeClimateTable, PrecipitationKind};
use crate::roofs::Roofs;

const PRECIPITATION_RADIUS: i32 = 10;
const CURTAIN_HALF_HEIGHT: f32 = 16.0;
const RAIN_SCROLL_SPEED: f32 = 16.0;
const SNOW_SCROLL_SPEED: f32 = 2.4;
const SNOW_SWAY_SPEED: f32 = 0.28;
const UV_VERTICAL_SCALE: f32 = 0.25;

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct WeatherVertex {
    pub block: [i32; 3],
    pub offset: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

#[derive(Clone, Debug, Default)]
pub struct PrecipitationMesh {
    pub rain: Vec<WeatherVertex>,
    pub snow: Vec<WeatherVertex>,
}

#[must_use]
pub fn build_precipitation_mesh(
    camera: DVec3,
    rain_level: f32,
    elapsed_secs: f32,
    roofs: &Roofs,
    climates: &BiomeClimateTable,
) -> PrecipitationMesh {
    let mut mesh = PrecipitationMesh::default();
    if !camera.is_finite() || !rain_level.is_finite() || rain_level <= 0.01 || !roofs.sky_light() {
        return mesh;
    }
    let intensity = rain_level.clamp(0.0, 1.0);
    let cx = camera.x.floor() as i32;
    let cy = camera.y.floor() as i32;
    let cz = camera.z.floor() as i32;
    let radius_sq = PRECIPITATION_RADIUS * PRECIPITATION_RADIUS;
    let radius_f = PRECIPITATION_RADIUS as f32;
    let min_band = camera.y as f32 - CURTAIN_HALF_HEIGHT;
    let max_band = camera.y as f32 + CURTAIN_HALF_HEIGHT;

    for dz in -PRECIPITATION_RADIUS..=PRECIPITATION_RADIUS {
        for dx in -PRECIPITATION_RADIUS..=PRECIPITATION_RADIUS {
            let dist_sq = dx * dx + dz * dz;
            if dist_sq > radius_sq || dist_sq == 0 {
                continue;
            }
            let wx = cx.saturating_add(dx);
            let wz = cz.saturating_add(dz);
            let surface = roofs.surface_at(wx, wz);
            let floor_y = surface.map_or(min_band, |s| s.top.max(min_band));
            if floor_y >= max_band {
                continue;
            }
            let eval_y = cy.max(floor_y.floor() as i32);
            let kind = climates.precipitation_at(
                surface.and_then(|s| s.biome_id),
                eval_y,
                roofs.sky_light(),
            );
            if kind == PrecipitationKind::None {
                continue;
            }

            let dist = (dist_sq as f32).sqrt();
            let edge_fade =
                (1.0 - ((dist - (radius_f - 3.0)) / 3.0).clamp(0.0, 1.0)).clamp(0.0, 1.0);
            let alpha = intensity * edge_fade * 0.85;
            if alpha <= 0.005 {
                continue;
            }

            let inv_dist = 0.5 / dist;
            let perp_x = -(dz as f32) * inv_dist;
            let perp_z = (dx as f32) * inv_dist;
            let phase = column_phase(wx, wz);
            let block = [wx, floor_y.floor() as i32, wz];
            let base_y = floor_y - block[1] as f32;
            let top_y = max_band - block[1] as f32;

            let (v_bottom, v_top, u0, u1, color, target) = match kind {
                PrecipitationKind::Rain => {
                    let scroll = elapsed_secs * RAIN_SCROLL_SPEED + phase * 4.0;
                    (
                        floor_y * UV_VERTICAL_SCALE + scroll,
                        max_band * UV_VERTICAL_SCALE + scroll,
                        0.0,
                        1.0,
                        [0.82, 0.88, 1.0, alpha],
                        &mut mesh.rain,
                    )
                }
                PrecipitationKind::Snow => {
                    let scroll = elapsed_secs * SNOW_SCROLL_SPEED + phase * 2.0;
                    let sway = (elapsed_secs * SNOW_SWAY_SPEED + phase * core::f32::consts::TAU)
                        .sin()
                        * 0.15;
                    (
                        floor_y * UV_VERTICAL_SCALE + scroll,
                        max_band * UV_VERTICAL_SCALE + scroll,
                        sway,
                        1.0 + sway,
                        [0.95, 0.97, 1.0, alpha],
                        &mut mesh.snow,
                    )
                }
                PrecipitationKind::None => continue,
            };

            push_curtain_quad(
                block,
                [0.5 - perp_x, 0.5 - perp_z, 0.5 + perp_x, 0.5 + perp_z],
                [base_y, top_y],
                [u0, u1, v_bottom, v_top],
                color,
                target,
            );
        }
    }
    mesh
}

fn push_curtain_quad(
    block: [i32; 3],
    xz: [f32; 4],
    y: [f32; 2],
    uv: [f32; 4],
    color: [f32; 4],
    target: &mut Vec<WeatherVertex>,
) {
    let [x0, z0, x1, z1] = xz;
    let [base_y, top_y] = y;
    let [u0, u1, v_bottom, v_top] = uv;
    let v0 = WeatherVertex {
        block,
        offset: [x0, base_y, z0],
        uv: [u0, v_bottom],
        color,
    };
    let v1 = WeatherVertex {
        block,
        offset: [x1, base_y, z1],
        uv: [u1, v_bottom],
        color,
    };
    let v2 = WeatherVertex {
        block,
        offset: [x1, top_y, z1],
        uv: [u1, v_top],
        color,
    };
    let v3 = WeatherVertex {
        block,
        offset: [x0, top_y, z0],
        uv: [u0, v_top],
        color,
    };
    target.extend_from_slice(&[v0, v1, v2, v0, v2, v3]);
}

fn column_phase(x: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b9) ^ (z as u32).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
    ((h ^ (h >> 16)) & 0xFFFF) as f32 / 65535.0
}
