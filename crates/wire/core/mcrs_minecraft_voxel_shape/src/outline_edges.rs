use alloc::vec::Vec;

use glam::Vec3;

use crate::Aabb;

const EPS: f32 = 1e-5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutlineEdge {
    pub start: [f32; 3],
    pub end: [f32; 3],
}

#[must_use]
pub fn outline_edges(boxes: &[Aabb]) -> Vec<OutlineEdge> {
    let solid: Vec<Aabb> = boxes.iter().copied().filter(non_degenerate).collect();
    let xs = coordinates(&solid, |corner| corner.x);
    let ys = coordinates(&solid, |corner| corner.y);
    let zs = coordinates(&solid, |corner| corner.z);
    let mut filled = Vec::new();
    for x in centers(&xs) {
        for y in centers(&ys) {
            for z in centers(&zs) {
                let center = Vec3::new(x, y, z);
                filled.push(
                    solid
                        .iter()
                        .any(|b| center.cmpgt(b.min).all() && center.cmplt(b.max).all()),
                );
            }
        }
    }

    let [nx, ny, nz] = [&xs, &ys, &zs].map(|coords| coords.len().saturating_sub(1));
    let is_filled = |[x, y, z]: [usize; 3]| {
        x < nx && y < ny && z < nz && filled.get((x * ny + y) * nz + z) == Some(&true)
    };
    let mut edges = Vec::new();
    for (axis, [along, us, vs]) in [[&xs, &ys, &zs], [&ys, &zs, &xs], [&zs, &xs, &ys]]
        .into_iter()
        .enumerate()
    {
        for (iu, &u) in us.iter().enumerate() {
            for (iv, &v) in vs.iter().enumerate() {
                let mut run_start = None;
                for (ia, &a) in along.iter().enumerate() {
                    let [before_u, before_v] = [iu.wrapping_sub(1), iv.wrapping_sub(1)];
                    let [c00, c10, c01, c11] = [
                        (before_u, before_v),
                        (iu, before_v),
                        (before_u, iv),
                        (iu, iv),
                    ]
                    .map(|(cu, cv)| is_filled(to_xyz(axis, [ia, cu, cv])));
                    let is_edge = (c00 != c10 || c01 != c11) && (c00 != c01 || c10 != c11);
                    match (run_start, is_edge) {
                        (None, true) => run_start = Some(a),
                        (Some(start), false) => {
                            edges.push(OutlineEdge {
                                start: to_xyz(axis, [start, u, v]),
                                end: to_xyz(axis, [a, u, v]),
                            });
                            run_start = None;
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    edges
}

const fn to_xyz<T: Copy>(axis: usize, [along, u, v]: [T; 3]) -> [T; 3] {
    match axis {
        0 => [along, u, v],
        1 => [v, along, u],
        _ => [u, v, along],
    }
}

fn non_degenerate(b: &Aabb) -> bool {
    (b.max - b.min).cmpgt(Vec3::splat(EPS)).all()
}

fn coordinates(boxes: &[Aabb], component: impl Fn(Vec3) -> f32) -> Vec<f32> {
    let mut values: Vec<f32> = boxes
        .iter()
        .flat_map(|b| [component(b.min), component(b.max)])
        .collect();
    values.sort_unstable_by(f32::total_cmp);
    values.dedup_by(|value, kept| *value - *kept <= EPS);
    values
}

fn centers(coordinates: &[f32]) -> impl Iterator<Item = f32> {
    coordinates
        .iter()
        .zip(coordinates.iter().skip(1))
        .map(|(low, high)| 0.5 * (low + high))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aabb((min, max): ([f32; 3], [f32; 3])) -> Aabb {
        Aabb {
            min: Vec3::from(min),
            max: Vec3::from(max),
        }
    }

    fn box_edges((min, max): ([f32; 3], [f32; 3])) -> Vec<OutlineEdge> {
        let mut edges = Vec::new();
        for axis in 0..3 {
            let [u, v] = [(axis + 1) % 3, (axis + 2) % 3];
            for (at_u, at_v) in [
                (min[u], min[v]),
                (max[u], min[v]),
                (min[u], max[v]),
                (max[u], max[v]),
            ] {
                let mut start = min;
                start[u] = at_u;
                start[v] = at_v;
                let mut end = start;
                end[axis] = max[axis];
                edges.push(OutlineEdge { start, end });
            }
        }
        edges
    }

    fn edge_list(edges: &[([f32; 3], [f32; 3])]) -> Vec<OutlineEdge> {
        edges
            .iter()
            .map(|&(start, end)| OutlineEdge { start, end })
            .collect()
    }

    fn sorted(mut edges: Vec<OutlineEdge>) -> Vec<OutlineEdge> {
        edges.sort_by_key(|edge| (edge.start.map(f32::to_bits), edge.end.map(f32::to_bits)));
        edges
    }

    #[test]
    fn outline_edges_match_canonical_block_shapes() {
        let unit = ([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
        let flat = ([0.0, 0.0, 0.0], [0.0, 1.0, 1.0]);
        let bottom_slab = ([0.0, 0.0, 0.0], [1.0, 0.5, 1.0]);
        let top_slab = ([0.0, 0.5, 0.0], [1.0, 1.0, 1.0]);
        let stair_top = ([0.0, 0.5, 0.0], [1.0, 1.0, 0.5]);
        let fence_post = ([0.375, 0.0, 0.375], [0.625, 1.0, 0.625]);
        let fence_east = ([0.625, 0.375, 0.4375], [1.0, 0.5625, 0.5625]);
        let diagonal_low = ([0.0, 0.0, 0.0], [0.5, 0.5, 1.0]);
        let diagonal_high = ([0.5, 0.5, 0.0], [1.0, 1.0, 1.0]);

        let stair = edge_list(&[
            ([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
            ([0.0, 0.0, 1.0], [1.0, 0.0, 1.0]),
            ([0.0, 0.5, 1.0], [1.0, 0.5, 1.0]),
            ([0.0, 0.5, 0.5], [1.0, 0.5, 0.5]),
            ([0.0, 1.0, 0.5], [1.0, 1.0, 0.5]),
            ([0.0, 1.0, 0.0], [1.0, 1.0, 0.0]),
            ([0.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            ([0.0, 0.0, 1.0], [0.0, 0.5, 1.0]),
            ([0.0, 0.5, 0.5], [0.0, 1.0, 0.5]),
            ([1.0, 0.0, 0.0], [1.0, 1.0, 0.0]),
            ([1.0, 0.0, 1.0], [1.0, 0.5, 1.0]),
            ([1.0, 0.5, 0.5], [1.0, 1.0, 0.5]),
            ([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            ([0.0, 0.5, 0.5], [0.0, 0.5, 1.0]),
            ([0.0, 1.0, 0.0], [0.0, 1.0, 0.5]),
            ([1.0, 0.0, 0.0], [1.0, 0.0, 1.0]),
            ([1.0, 0.5, 0.5], [1.0, 0.5, 1.0]),
            ([1.0, 1.0, 0.0], [1.0, 1.0, 0.5]),
        ]);
        let diagonal = edge_list(&[
            ([0.0, 0.0, 0.0], [0.5, 0.0, 0.0]),
            ([0.0, 0.5, 0.0], [1.0, 0.5, 0.0]),
            ([0.5, 1.0, 0.0], [1.0, 1.0, 0.0]),
            ([0.0, 0.0, 1.0], [0.5, 0.0, 1.0]),
            ([0.0, 0.5, 1.0], [1.0, 0.5, 1.0]),
            ([0.5, 1.0, 1.0], [1.0, 1.0, 1.0]),
            ([0.0, 0.0, 0.0], [0.0, 0.5, 0.0]),
            ([0.5, 0.0, 0.0], [0.5, 1.0, 0.0]),
            ([1.0, 0.5, 0.0], [1.0, 1.0, 0.0]),
            ([0.0, 0.0, 1.0], [0.0, 0.5, 1.0]),
            ([0.5, 0.0, 1.0], [0.5, 1.0, 1.0]),
            ([1.0, 0.5, 1.0], [1.0, 1.0, 1.0]),
            ([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            ([0.5, 0.0, 0.0], [0.5, 0.0, 1.0]),
            ([0.0, 0.5, 0.0], [0.0, 0.5, 1.0]),
            ([0.5, 0.5, 0.0], [0.5, 0.5, 1.0]),
            ([1.0, 0.5, 0.0], [1.0, 0.5, 1.0]),
            ([0.5, 1.0, 0.0], [0.5, 1.0, 1.0]),
            ([1.0, 1.0, 0.0], [1.0, 1.0, 1.0]),
        ]);

        for (shape, boxes, expected) in [
            ("empty", &[][..], Vec::new()),
            ("degenerate", &[flat], Vec::new()),
            ("unit cube", &[unit], box_edges(unit)),
            ("bottom slab", &[bottom_slab], box_edges(bottom_slab)),
            ("stacked slabs", &[bottom_slab, top_slab], box_edges(unit)),
            ("stair", &[bottom_slab, stair_top], stair),
            (
                "fence post with arm",
                &[fence_post, fence_east],
                [box_edges(fence_post), box_edges(fence_east)].concat(),
            ),
            ("diagonal touch", &[diagonal_low, diagonal_high], diagonal),
        ] {
            let boxes: Vec<Aabb> = boxes.iter().copied().map(aabb).collect();
            assert_eq!(sorted(outline_edges(&boxes)), sorted(expected), "{shape}");
        }
    }
}
