use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_voxel_shape::Aabb;
use mcrs_voxel::BlockPos;

pub const CRACK_OFFSET: f32 = 0.002;
const COORD_EPS: f32 = 1e-5;

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct OutlineVertex {
    pub block: [i32; 3],
    pub offset: [f32; 3],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CrackVertex {
    pub block: [i32; 3],
    pub offset: [f32; 3],
    pub uv: [f32; 2],
}

#[must_use]
pub fn should_show_outline(mode: GameMode, hud_hidden: bool) -> bool {
    mode != GameMode::Spectator && !hud_hidden
}

struct ShapeGrid {
    xs: Vec<f32>,
    ys: Vec<f32>,
    zs: Vec<f32>,
    nx: usize,
    ny: usize,
    nz: usize,
    cells: Vec<bool>,
}

impl ShapeGrid {
    fn build(boxes: &[Aabb]) -> Option<Self> {
        let mut xs = Vec::new();
        let mut ys = Vec::new();
        let mut zs = Vec::new();
        for aabb in boxes {
            if aabb.max.x <= aabb.min.x || aabb.max.y <= aabb.min.y || aabb.max.z <= aabb.min.z {
                continue;
            }
            xs.push(aabb.min.x);
            xs.push(aabb.max.x);
            ys.push(aabb.min.y);
            ys.push(aabb.max.y);
            zs.push(aabb.min.z);
            zs.push(aabb.max.z);
        }
        dedup_coords(&mut xs);
        dedup_coords(&mut ys);
        dedup_coords(&mut zs);
        if xs.len() < 2 || ys.len() < 2 || zs.len() < 2 {
            return None;
        }
        let nx = xs.len() - 1;
        let ny = ys.len() - 1;
        let nz = zs.len() - 1;
        let mut cells = vec![false; nx * ny * nz];
        for (ix, x_pair) in xs.windows(2).enumerate() {
            let (Some(&x0), Some(&x1)) = (x_pair.first(), x_pair.get(1)) else {
                continue;
            };
            let mx = 0.5 * (x0 + x1);
            for (iy, y_pair) in ys.windows(2).enumerate() {
                let (Some(&y0), Some(&y1)) = (y_pair.first(), y_pair.get(1)) else {
                    continue;
                };
                let my = 0.5 * (y0 + y1);
                for (iz, z_pair) in zs.windows(2).enumerate() {
                    let (Some(&z0), Some(&z1)) = (z_pair.first(), z_pair.get(1)) else {
                        continue;
                    };
                    let mz = 0.5 * (z0 + z1);
                    let filled = boxes.iter().any(|aabb| {
                        mx > aabb.min.x
                            && mx < aabb.max.x
                            && my > aabb.min.y
                            && my < aabb.max.y
                            && mz > aabb.min.z
                            && mz < aabb.max.z
                    });
                    if let Some(slot) = cells.get_mut((ix * ny + iy) * nz + iz) {
                        *slot = filled;
                    }
                }
            }
        }
        Some(Self {
            xs,
            ys,
            zs,
            nx,
            ny,
            nz,
            cells,
        })
    }

    fn occupied(&self, ix: isize, iy: isize, iz: isize) -> bool {
        let (Ok(ix), Ok(iy), Ok(iz)) = (
            usize::try_from(ix),
            usize::try_from(iy),
            usize::try_from(iz),
        ) else {
            return false;
        };
        if ix >= self.nx || iy >= self.ny || iz >= self.nz {
            return false;
        }
        self.cells
            .get((ix * self.ny + iy) * self.nz + iz)
            .copied()
            .unwrap_or(false)
    }

    fn emit_x_edges(&self, out: &mut Vec<([f32; 3], [f32; 3])>) {
        for iy in 0..=self.ny {
            let Some(&y) = self.ys.get(iy) else { continue };
            let iy_s = iy as isize;
            for iz in 0..=self.nz {
                let Some(&z) = self.zs.get(iz) else { continue };
                let iz_s = iz as isize;
                let mut run_start = None;
                for ix in 0..self.nx {
                    let ix_s = ix as isize;
                    let on = is_silhouette_edge(
                        self.occupied(ix_s, iy_s - 1, iz_s - 1),
                        self.occupied(ix_s, iy_s, iz_s - 1),
                        self.occupied(ix_s, iy_s - 1, iz_s),
                        self.occupied(ix_s, iy_s, iz_s),
                    );
                    flush_segment(on, ix, &mut run_start, |start, end| {
                        push_span(&self.xs, start, end, |x| [x, y, z], out);
                    });
                }
                if let Some(start) = run_start {
                    push_span(&self.xs, start, self.nx, |x| [x, y, z], out);
                }
            }
        }
    }

    fn emit_y_edges(&self, out: &mut Vec<([f32; 3], [f32; 3])>) {
        for ix in 0..=self.nx {
            let Some(&x) = self.xs.get(ix) else { continue };
            let ix_s = ix as isize;
            for iz in 0..=self.nz {
                let Some(&z) = self.zs.get(iz) else { continue };
                let iz_s = iz as isize;
                let mut run_start = None;
                for iy in 0..self.ny {
                    let iy_s = iy as isize;
                    let on = is_silhouette_edge(
                        self.occupied(ix_s - 1, iy_s, iz_s - 1),
                        self.occupied(ix_s, iy_s, iz_s - 1),
                        self.occupied(ix_s - 1, iy_s, iz_s),
                        self.occupied(ix_s, iy_s, iz_s),
                    );
                    flush_segment(on, iy, &mut run_start, |start, end| {
                        push_span(&self.ys, start, end, |y| [x, y, z], out);
                    });
                }
                if let Some(start) = run_start {
                    push_span(&self.ys, start, self.ny, |y| [x, y, z], out);
                }
            }
        }
    }

    fn emit_z_edges(&self, out: &mut Vec<([f32; 3], [f32; 3])>) {
        for ix in 0..=self.nx {
            let Some(&x) = self.xs.get(ix) else { continue };
            let ix_s = ix as isize;
            for iy in 0..=self.ny {
                let Some(&y) = self.ys.get(iy) else { continue };
                let iy_s = iy as isize;
                let mut run_start = None;
                for iz in 0..self.nz {
                    let iz_s = iz as isize;
                    let on = is_silhouette_edge(
                        self.occupied(ix_s - 1, iy_s - 1, iz_s),
                        self.occupied(ix_s, iy_s - 1, iz_s),
                        self.occupied(ix_s - 1, iy_s, iz_s),
                        self.occupied(ix_s, iy_s, iz_s),
                    );
                    flush_segment(on, iz, &mut run_start, |start, end| {
                        push_span(&self.zs, start, end, |z| [x, y, z], out);
                    });
                }
                if let Some(start) = run_start {
                    push_span(&self.zs, start, self.nz, |z| [x, y, z], out);
                }
            }
        }
    }

    fn emit_crack_faces(&self, block: [i32; 3], out: &mut Vec<CrackVertex>) {
        for ix in 0..self.nx {
            let (Some(&x0), Some(&x1)) = (self.xs.get(ix), self.xs.get(ix + 1)) else {
                continue;
            };
            let ix_s = ix as isize;
            for iy in 0..self.ny {
                let (Some(&y0), Some(&y1)) = (self.ys.get(iy), self.ys.get(iy + 1)) else {
                    continue;
                };
                let iy_s = iy as isize;
                for iz in 0..self.nz {
                    let (Some(&z0), Some(&z1)) = (self.zs.get(iz), self.zs.get(iz + 1)) else {
                        continue;
                    };
                    let iz_s = iz as isize;
                    if !self.occupied(ix_s, iy_s, iz_s) {
                        continue;
                    }
                    if !self.occupied(ix_s + 1, iy_s, iz_s) {
                        let x = x1 + CRACK_OFFSET;
                        push_quad(
                            out,
                            block,
                            [[x, y0, z1], [x, y0, z0], [x, y1, z0], [x, y1, z1]],
                            [
                                [1.0 - z1, 1.0 - y0],
                                [1.0 - z0, 1.0 - y0],
                                [1.0 - z0, 1.0 - y1],
                                [1.0 - z1, 1.0 - y1],
                            ],
                        );
                    }
                    if !self.occupied(ix_s - 1, iy_s, iz_s) {
                        let x = x0 - CRACK_OFFSET;
                        push_quad(
                            out,
                            block,
                            [[x, y0, z0], [x, y0, z1], [x, y1, z1], [x, y1, z0]],
                            [
                                [z0, 1.0 - y0],
                                [z1, 1.0 - y0],
                                [z1, 1.0 - y1],
                                [z0, 1.0 - y1],
                            ],
                        );
                    }
                    if !self.occupied(ix_s, iy_s + 1, iz_s) {
                        let y = y1 + CRACK_OFFSET;
                        push_quad(
                            out,
                            block,
                            [[x0, y, z1], [x1, y, z1], [x1, y, z0], [x0, y, z0]],
                            [[x0, z1], [x1, z1], [x1, z0], [x0, z0]],
                        );
                    }
                    if !self.occupied(ix_s, iy_s - 1, iz_s) {
                        let y = y0 - CRACK_OFFSET;
                        push_quad(
                            out,
                            block,
                            [[x0, y, z0], [x1, y, z0], [x1, y, z1], [x0, y, z1]],
                            [
                                [x0, 1.0 - z0],
                                [x1, 1.0 - z0],
                                [x1, 1.0 - z1],
                                [x0, 1.0 - z1],
                            ],
                        );
                    }
                    if !self.occupied(ix_s, iy_s, iz_s + 1) {
                        let z = z1 + CRACK_OFFSET;
                        push_quad(
                            out,
                            block,
                            [[x0, y0, z], [x1, y0, z], [x1, y1, z], [x0, y1, z]],
                            [
                                [x0, 1.0 - y0],
                                [x1, 1.0 - y0],
                                [x1, 1.0 - y1],
                                [x0, 1.0 - y1],
                            ],
                        );
                    }
                    if !self.occupied(ix_s, iy_s, iz_s - 1) {
                        let z = z0 - CRACK_OFFSET;
                        push_quad(
                            out,
                            block,
                            [[x1, y0, z], [x0, y0, z], [x0, y1, z], [x1, y1, z]],
                            [
                                [1.0 - x1, 1.0 - y0],
                                [1.0 - x0, 1.0 - y0],
                                [1.0 - x0, 1.0 - y1],
                                [1.0 - x1, 1.0 - y1],
                            ],
                        );
                    }
                }
            }
        }
    }
}

fn dedup_coords(coords: &mut Vec<f32>) {
    coords.sort_by(f32::total_cmp);
    coords.dedup_by(|right, left| (*right - *left).abs() <= COORD_EPS);
}

fn is_silhouette_edge(c00: bool, c10: bool, c01: bool, c11: bool) -> bool {
    let count = u8::from(c00) + u8::from(c10) + u8::from(c01) + u8::from(c11);
    match count {
        1 | 3 => true,
        2 => (c00 && c11) || (c10 && c01),
        _ => false,
    }
}

fn push_span(
    coords: &[f32],
    start: usize,
    end: usize,
    point: impl Fn(f32) -> [f32; 3],
    out: &mut Vec<([f32; 3], [f32; 3])>,
) {
    if let (Some(&a), Some(&b)) = (coords.get(start), coords.get(end)) {
        out.push((point(a), point(b)));
    }
}

fn flush_segment(
    on: bool,
    index: usize,
    run_start: &mut Option<usize>,
    mut emit: impl FnMut(usize, usize),
) {
    match (on, *run_start) {
        (true, None) => *run_start = Some(index),
        (false, Some(start)) => {
            emit(start, index);
            *run_start = None;
        }
        _ => {}
    }
}

fn push_quad(
    out: &mut Vec<CrackVertex>,
    block: [i32; 3],
    corners: [[f32; 3]; 4],
    uvs: [[f32; 2]; 4],
) {
    let [p0, p1, p2, p3] = corners;
    let [u0, u1, u2, u3] = uvs;
    let v0 = CrackVertex {
        block,
        offset: p0,
        uv: u0,
    };
    let v1 = CrackVertex {
        block,
        offset: p1,
        uv: u1,
    };
    let v2 = CrackVertex {
        block,
        offset: p2,
        uv: u2,
    };
    let v3 = CrackVertex {
        block,
        offset: p3,
        uv: u3,
    };
    out.extend_from_slice(&[v0, v1, v2, v0, v2, v3]);
}

#[must_use]
pub fn outline_edges(boxes: &[Aabb]) -> Vec<([f32; 3], [f32; 3])> {
    let Some(grid) = ShapeGrid::build(boxes) else {
        return Vec::new();
    };
    let mut edges = Vec::new();
    grid.emit_x_edges(&mut edges);
    grid.emit_y_edges(&mut edges);
    grid.emit_z_edges(&mut edges);
    edges
}

pub fn append_outline_vertices(pos: BlockPos, boxes: &[Aabb], out: &mut Vec<OutlineVertex>) {
    let block = [pos.x, pos.y, pos.z];
    for (start, end) in outline_edges(boxes) {
        out.push(OutlineVertex {
            block,
            offset: start,
        });
        out.push(OutlineVertex { block, offset: end });
    }
}

pub fn crack_quads(pos: BlockPos, boxes: &[Aabb], out: &mut Vec<CrackVertex>) {
    let Some(grid) = ShapeGrid::build(boxes) else {
        return;
    };
    grid.emit_crack_faces([pos.x, pos.y, pos.z], out);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BlockOverlay;
    use glam::Vec3;

    const FULL_CUBE: Aabb = Aabb {
        min: Vec3::ZERO,
        max: Vec3::ONE,
    };

    const BOTTOM_SLAB: Aabb = Aabb {
        min: Vec3::ZERO,
        max: Vec3::new(1.0, 0.5, 1.0),
    };

    const TOP_HALF_BACK: Aabb = Aabb {
        min: Vec3::new(0.0, 0.5, 0.0),
        max: Vec3::new(1.0, 1.0, 0.5),
    };

    #[test]
    fn outline_edges_match_block_selection_shape_boxes_and_hide_in_spectator() {
        assert!(outline_edges(&[]).is_empty());

        let cube_edges = outline_edges(&[FULL_CUBE]);
        assert_eq!(cube_edges.len(), 12);

        let slab_edges = outline_edges(&[BOTTOM_SLAB]);
        assert_eq!(slab_edges.len(), 12);
        assert!(slab_edges.iter().all(|(a, b)| a[1] <= 0.5 && b[1] <= 0.5));

        let double_slab = [
            BOTTOM_SLAB,
            Aabb {
                min: Vec3::new(0.0, 0.5, 0.0),
                max: Vec3::ONE,
            },
        ];
        assert_eq!(outline_edges(&double_slab).len(), 12);

        let stair_edges = outline_edges(&[BOTTOM_SLAB, TOP_HALF_BACK]);
        assert_eq!(stair_edges.len(), 18);
        assert!(
            stair_edges.iter().any(|&(a, b)| {
                (a == [0.0, 0.5, 0.5] && b == [1.0, 0.5, 0.5])
                    || (b == [0.0, 0.5, 0.5] && a == [1.0, 0.5, 0.5])
            }),
            "concave stair crease is kept"
        );
        assert!(
            !stair_edges.iter().any(|&(a, b)| {
                (a == [0.0, 0.5, 0.0] && b == [1.0, 0.5, 0.0])
                    || (b == [0.0, 0.5, 0.0] && a == [1.0, 0.5, 0.0])
            }),
            "coplanar seam on flat back face is omitted"
        );

        assert!(should_show_outline(GameMode::Survival, false));
        assert!(should_show_outline(GameMode::Creative, false));
        assert!(should_show_outline(GameMode::Adventure, false));
        assert!(!should_show_outline(GameMode::Spectator, false));
        assert!(!should_show_outline(GameMode::Survival, true));

        let mut overlay = BlockOverlay::default();
        let pos = BlockPos::new(2, 64, -3);
        overlay.set_selection(Some(pos), &[FULL_CUBE], GameMode::Survival, false);
        assert!(overlay.selection.is_some());
        overlay.set_selection(Some(pos), &[FULL_CUBE], GameMode::Spectator, false);
        assert!(overlay.selection.is_none());
        overlay.set_selection(Some(pos), &[FULL_CUBE], GameMode::Creative, true);
        assert!(overlay.selection.is_none());
    }

    #[test]
    fn crack_quads_expand_outward_with_ccw_winding() {
        let mut vertices = Vec::new();
        crack_quads(BlockPos::new(1, 2, 3), &[FULL_CUBE], &mut vertices);
        assert_eq!(vertices.len(), 36);
        let (triangles, remainder) = vertices.as_chunks::<3>();
        assert!(remainder.is_empty());
        for [c0, c1, c2] in triangles {
            let v0 = Vec3::from_array(c0.offset);
            let v1 = Vec3::from_array(c1.offset);
            let v2 = Vec3::from_array(c2.offset);
            let normal = (v1 - v0).cross(v2 - v0);
            let center = (v0 + v1 + v2) / 3.0 - Vec3::splat(0.5);
            assert!(
                normal.dot(center) > 0.0,
                "triangle winding must face outward: normal={normal:?} center={center:?}"
            );
        }
        assert!(
            vertices
                .iter()
                .any(|v| (v.offset[0] - (1.0 + CRACK_OFFSET)).abs() < 1e-6)
        );
        assert!(
            vertices
                .iter()
                .any(|v| (v.offset[0] + CRACK_OFFSET).abs() < 1e-6)
        );

        let mut stair_vertices = Vec::new();
        crack_quads(
            BlockPos::new(0, 0, 0),
            &[BOTTOM_SLAB, TOP_HALF_BACK],
            &mut stair_vertices,
        );
        assert!(
            !stair_vertices.is_empty(),
            "multi-box shapes emit exposed crack quads"
        );
        assert_eq!(stair_vertices.len() % 6, 0);
    }
}
