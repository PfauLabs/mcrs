use mcrs_minecraft_core::put;
use mcrs_minecraft_core::{CardinalLight, Direction};
use mcrs_minecraft_mesh_block::block::{BlockInfo, Fluid};
use mcrs_minecraft_mesh_block::smooth_light::{CellLight, VertexLight};
use mcrs_minecraft_mesh_format::pack::SECTION_SIZE;
use mcrs_minecraft_mesh_format::pack::{
    FACE_FLUID, FACE_FLUID_SHADE, FACE_NONE, FACE_SPRITE, FACE_WORDS, FLUID_INSET, MODEL_STEPS,
};
use mcrs_minecraft_mesh_format::pass::Pass;
use mcrs_minecraft_mesh_format::tint::Tint;

use super::cube;
use super::model::{self, UNGROUPED};
use super::scratch::{
    COLUMNS, COVER_SEE_THROUGH, Columns, FLUID_AMOUNT, FLUID_KINDS, FLUID_LAVA, Face, NOT_FLAT,
    Scratch, Sloped, block_info, border_index, cell, column_index, fluid_kind, section_cell,
    set_bit,
};
use super::sweep::{FLUID_KEY, PASS_KEY_BITS};
use crate::biome_tint::BlockColors;
use crate::quad_sink::Sink;
use mcrs_minecraft_mesh_format::face_shade::face_normal;
use mcrs_minecraft_volume::BiomeVolume;

const FLUID_FULL: u8 = 9;

fn fluid_shade_byte(table: CardinalLight, direction: Direction) -> u8 {
    let factor = match direction {
        Direction::Up | Direction::Down => table.factor(direction),
        _ => table.factor(Direction::Up) * table.factor(direction),
    };
    (255.0 * factor + 0.5).floor().clamp(0.0, 255.0) as u8
}

const IN_SECTION: u32 = ((1 << SECTION_SIZE) - 1) << 1;

const CORNER_XZ: [[f32; 2]; 4] = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];

const SIDE_CORNERS: [[usize; 2]; 4] = [[0, 3], [2, 1], [1, 0], [3, 2]];

#[inline]
fn side_corner_xz(face: usize, corner: usize) -> [f32; 2] {
    let normal = face_normal(face);
    let [x, z] = CORNER_XZ.get(corner).copied().unwrap_or_default();
    [
        x - normal[0] as f32 * FLUID_INSET,
        z - normal[2] as f32 * FLUID_INSET,
    ]
}

#[inline]
fn same_fluid(cell: u8, kind: usize) -> bool {
    cell != 0 && fluid_kind(cell) == kind
}

#[inline]
fn drop_steps(ninths: u8) -> u8 {
    (f32::from(FLUID_FULL - ninths) * MODEL_STEPS / f32::from(FLUID_FULL)).round() as u8
}

#[inline]
fn exact_ninths((num, den): (i32, i32)) -> Option<u8> {
    (num % den == 0).then(|| (num / den) as u8)
}

#[inline]
fn weigh(num: &mut i32, den: &mut i32, sample: Option<u8>) {
    let Some(height) = sample else { return };
    let weight = if height >= 8 { 10 } else { 1 };
    *num += i32::from(height) * weight;
    *den += weight;
}

#[inline]
fn group_face(kind: usize, face: usize) -> u64 {
    if kind == fluid_kind(FLUID_LAVA) {
        face as u64
    } else {
        u64::from(FACE_NONE)
    }
}

#[inline]
fn side_sprite(fluid: Fluid, front_cover: u8) -> u16 {
    match fluid.overlay {
        Some(overlay) if front_cover & COVER_SEE_THROUGH != 0 => overlay,
        _ => fluid.flow,
    }
}

impl Scratch {
    pub(super) fn fluid_surfaces(&mut self) {
        self.sloped.clear();
        if self.fluid_kinds == 0 {
            return;
        }
        *self.flat_columns = [[[0; COLUMNS]; 3]; FLUID_KINDS];
        self.flat_drop.fill(NOT_FLAT);

        for z in 0..SECTION_SIZE as i32 {
            for x in 0..SECTION_SIZE as i32 {
                let column = column_index(1, x, 0, z);
                let [[_, water, _], [_, lava, _]] = &*self.fluid_columns;
                let mut rows = (cell(water, column) | cell(lava, column)) & IN_SECTION;
                while rows != 0 {
                    let y = rows.trailing_zeros() as i32 - 1;
                    rows &= rows - 1;
                    let here = cell(&*self.fluid, border_index(x, y, z));
                    let kind = fluid_kind(here);
                    let above = cell(&*self.fluid, border_index(x, y + 1, z));
                    let own = if same_fluid(above, kind) {
                        FLUID_FULL
                    } else {
                        here & FLUID_AMOUNT
                    };
                    if own == FLUID_FULL {
                        self.mark_flat([x, y, z], kind, 0);
                        continue;
                    }

                    let corners = [
                        self.corner_height([x, y, z], kind, own, -1, -1),
                        self.corner_height([x, y, z], kind, own, -1, 1),
                        self.corner_height([x, y, z], kind, own, 1, 1),
                        self.corner_height([x, y, z], kind, own, 1, -1),
                    ];
                    let flow = self.flow_angle([x, y, z], kind, own);
                    let level = exact_ninths(corners[0]).filter(|_| {
                        flow.is_none()
                            && corners
                                .iter()
                                .all(|&c| exact_ninths(c) == exact_ninths(corners[0]))
                    });
                    match level {
                        Some(ninths) => self.mark_flat([x, y, z], kind, drop_steps(ninths)),
                        None => self.sloped.push(Sloped {
                            cell: [x, y, z],
                            corners: corners.map(|(num, den)| {
                                num as f32 / (den as f32 * f32::from(FLUID_FULL))
                            }),
                            flow,
                        }),
                    }
                }
            }
        }
    }

    fn mark_flat(&mut self, [x, y, z]: [i32; 3], kind: usize, drop: u8) {
        put(&mut *self.flat_drop, section_cell(x, y, z), drop);
        let Some(flat) = self.flat_columns.get_mut(kind) else {
            return;
        };
        for (axis, (columns, along)) in flat.iter_mut().zip([x, y, z]).enumerate() {
            set_bit(columns, column_index(axis, x, y, z), 1 << (along + 1));
        }
    }

    fn height_sample(&self, x: i32, y: i32, z: i32, kind: usize) -> Option<u8> {
        let index = border_index(x, y, z);
        let here = cell(&*self.fluid, index);
        if same_fluid(here, kind) {
            let above = cell(&*self.fluid, border_index(x, y + 1, z));
            return Some(if same_fluid(above, kind) {
                FLUID_FULL
            } else {
                here & FLUID_AMOUNT
            });
        }
        (!cell(&*self.occludes, index)).then_some(0)
    }

    fn corner_height(
        &self,
        [x, y, z]: [i32; 3],
        kind: usize,
        own: u8,
        dx: i32,
        dz: i32,
    ) -> (i32, i32) {
        let full = (i32::from(FLUID_FULL), 1);
        let a = self.height_sample(x + dx, y, z, kind);
        let b = self.height_sample(x, y, z + dz, kind);
        if a == Some(FLUID_FULL) || b == Some(FLUID_FULL) {
            return full;
        }
        let mut num = 0;
        let mut den = 0;
        if a.unwrap_or(0) > 0 || b.unwrap_or(0) > 0 {
            let diagonal = self.height_sample(x + dx, y, z + dz, kind);
            if diagonal == Some(FLUID_FULL) {
                return full;
            }
            weigh(&mut num, &mut den, diagonal);
        }
        weigh(&mut num, &mut den, Some(own));
        weigh(&mut num, &mut den, a);
        weigh(&mut num, &mut den, b);
        (num, den)
    }

    fn flow_angle(&self, [x, y, z]: [i32; 3], kind: usize, own: u8) -> Option<f32> {
        let ninth = 1.0 / f32::from(FLUID_FULL);
        let own_height = f32::from(own) * ninth;
        let mut flow_x = 0.0f32;
        let mut flow_z = 0.0f32;
        for face in 2..6usize {
            let normal = face_normal(face);
            let side = [x + normal[0], y + normal[1], z + normal[2]];
            let index = border_index(side[0], side[1], side[2]);
            let fluid = cell(&*self.fluid, index);
            if fluid != 0 && fluid_kind(fluid) != kind {
                continue;
            }
            let distance = if fluid != 0 {
                own_height - f32::from(fluid & FLUID_AMOUNT) * ninth
            } else if cell(&*self.occludes, index) {
                0.0
            } else {
                let below = cell(&*self.fluid, border_index(side[0], side[1] - 1, side[2]));
                if same_fluid(below, kind) {
                    own_height - (f32::from(below & FLUID_AMOUNT) * ninth - 8.0 * ninth)
                } else {
                    0.0
                }
            };
            flow_x += normal[0] as f32 * distance;
            flow_z += normal[2] as f32 * distance;
        }
        (flow_x != 0.0 || flow_z != 0.0).then(|| flow_z.atan2(flow_x) - std::f32::consts::FRAC_PI_2)
    }

    pub(super) fn greedy_fluids(
        &mut self,
        catalog: &[BlockInfo],
        colors: &BlockColors<impl BiomeVolume>,
        sink: &mut Sink,
    ) {
        for kind in 0..FLUID_KINDS {
            if self.fluid_kinds >> kind & 1 == 0 {
                continue;
            }
            for face in 0..6usize {
                self.sweep(
                    catalog,
                    colors,
                    sink,
                    Columns::Fluid(kind),
                    face,
                    group_face(kind, face),
                );
            }
        }
    }

    pub(super) fn fluid_face(
        &self,
        catalog: &[BlockInfo],
        local: [i32; 3],
        face: usize,
    ) -> Option<Face> {
        let here = border_index(local[0], local[1], local[2]);
        let info = block_info(catalog, cell(&*self.states, here));
        let fluid = info.fluid?;
        let drop = cell(&*self.flat_drop, section_cell(local[0], local[1], local[2]));

        if cell(&*self.cover, here) >> face & 1 == 1 {
            return None;
        }
        let normal = face_normal(face);
        let front = [
            local[0] + normal[0],
            local[1] + normal[1],
            local[2] + normal[2],
        ];
        let front_index = border_index(front[0], front[1], front[2]);
        let front_cover = cell(&*self.cover, front_index);
        if front_cover >> (face ^ 1) & 1 == 1 && !(face == 1 && drop > 0) {
            return None;
        }

        let vertical = if face == 0 {
            border_index(local[0], local[1] - 1, local[2])
        } else {
            border_index(local[0], local[1] + 1, local[2])
        };
        let light = fluid_light(
            cell(&*self.light, here),
            cell(&*self.light, vertical),
            info.light.emission,
        );

        let sprite = if face < 2 {
            fluid.still
        } else {
            side_sprite(fluid, front_cover)
        };

        let mut words = [0u32; FACE_WORDS];
        FACE_SPRITE.set(&mut words, u64::from(sprite));
        cube::set_corners(&mut words, [0; 4], [light; 4]);
        FACE_FLUID_SHADE.set(&mut words, 1);
        if face >= 2 {
            FACE_FLUID.set(&mut words, 1);
        }

        let pass = if fluid.lava {
            Pass::Solid
        } else {
            Pass::Translucent
        };
        Some(Face {
            key: pass as u8 | drop << PASS_KEY_BITS | FLUID_KEY,
            tint: fluid_tint(fluid),
            tint_at: local,
            words,
        })
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one loop shares the cell's corner heights, light and faces"
    )]
    pub(super) fn fluid_models(
        &mut self,
        catalog: &[BlockInfo],
        colors: &BlockColors<impl BiomeVolume>,
    ) {
        let sloped = std::mem::take(&mut self.sloped);
        for slope in &sloped {
            let [x, y, z] = slope.cell;
            let here = border_index(x, y, z);
            let info = block_info(catalog, cell(&*self.states, here));
            let Some(fluid) = info.fluid else {
                continue;
            };
            let kind = fluid_kind(cell(&*self.fluid, here));
            let emission = info.light.emission;
            let pass = if fluid.lava {
                Pass::Solid
            } else {
                Pass::Translucent
            };
            let tint = colors.color(&mut self.blend, fluid_tint(fluid), slope.cell);
            let out = &mut pass.of_mut(&mut self.models_by_pass)[UNGROUPED];

            let mut corners = slope.corners;
            let facing = |face: usize| {
                let normal = face_normal(face);
                border_index(x + normal[0], y + normal[1], z + normal[2])
            };
            let open = |face: usize| {
                let index = facing(face);
                cell(&*self.cover, here) >> face & 1 == 0
                    && !same_fluid(cell(&*self.fluid, index), kind)
                    && cell(&*self.cover, index) >> (face ^ 1) & 1 == 0
            };
            let lowest = corners.iter().copied().fold(f32::INFINITY, f32::min);
            let above = facing(1);
            let up = cell(&*self.cover, here) >> 1 & 1 == 0
                && !same_fluid(cell(&*self.fluid, above), kind)
                && (cell(&*self.cover, above) & 1 == 0 || lowest < 1.0);
            let down = open(0);
            let bottom = if down { FLUID_INSET } else { 0.0 };

            let light = |a: usize, b: usize| {
                [fluid_light(cell(&*self.light, a), cell(&*self.light, b), emission); 4]
            };
            let side_light = light(here, above);

            let (fx, fy, fz) = (x as f32, y as f32, z as f32);
            if up {
                corners = corners.map(|corner| corner - FLUID_INSET);
                let [nw, sw, se, ne] = corners;
                let (sprite, uvs) = match slope.flow {
                    None => (
                        fluid.still,
                        [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
                    ),
                    Some(angle) => {
                        let (sin, cos) = (angle.sin() * 0.25, angle.cos() * 0.25);
                        (
                            fluid.flow,
                            [
                                [0.5 - cos - sin, 0.5 - cos + sin],
                                [0.5 - cos + sin, 0.5 + cos + sin],
                                [0.5 + cos + sin, 0.5 + cos - sin],
                                [0.5 + cos - sin, 0.5 - cos - sin],
                            ],
                        )
                    }
                };
                model::push(
                    out,
                    &model::Quad {
                        positions: [
                            [fx, fy + nw, fz],
                            [fx, fy + sw, fz + 1.0],
                            [fx + 1.0, fy + se, fz + 1.0],
                            [fx + 1.0, fy + ne, fz],
                        ],
                        uvs,
                        shade: [fluid_shade_byte(self.shade, Direction::Up); 4],
                        light: light(here, above),
                        tint,
                        sprite,
                    },
                );
            }

            if down {
                model::push(
                    out,
                    &model::Quad {
                        positions: [
                            [fx, fy + bottom, fz],
                            [fx + 1.0, fy + bottom, fz],
                            [fx + 1.0, fy + bottom, fz + 1.0],
                            [fx, fy + bottom, fz + 1.0],
                        ],
                        uvs: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                        shade: [fluid_shade_byte(self.shade, Direction::Down); 4],
                        light: light(border_index(x, y - 1, z), here),
                        tint,
                        sprite: fluid.still,
                    },
                );
            }

            for (face, [i0, i1]) in (2..6usize).zip(SIDE_CORNERS) {
                if !open(face) {
                    continue;
                }
                let (Some(&c0), Some(&c1)) = (corners.get(i0), corners.get(i1)) else {
                    continue;
                };
                let [x0, z0] = side_corner_xz(face, i0);
                let [x1, z1] = side_corner_xz(face, i1);
                let (x0, z0) = (fx + x0, fz + z0);
                let (x1, z1) = (fx + x1, fz + z1);
                model::push(
                    out,
                    &model::Quad {
                        positions: [
                            [x0, fy + c0, z0],
                            [x1, fy + c1, z1],
                            [x1, fy + bottom, z1],
                            [x0, fy + bottom, z0],
                        ],
                        uvs: [
                            [0.0, (1.0 - c0) * 0.5],
                            [0.5, (1.0 - c1) * 0.5],
                            [0.5, 0.5],
                            [0.0, 0.5],
                        ],
                        shade: [fluid_shade_byte(
                            self.shade,
                            if face < 4 {
                                Direction::North
                            } else {
                                Direction::East
                            },
                        ); 4],
                        light: side_light,
                        tint,
                        sprite: side_sprite(fluid, cell(&*self.cover, facing(face))),
                    },
                );
            }
        }
        self.sloped = sloped;
    }
}

fn fluid_tint(fluid: Fluid) -> Tint {
    if fluid.lava { Tint::None } else { Tint::Water }
}

fn fluid_light(first: u8, second: u8, emission: u8) -> VertexLight {
    let (first, second) = (
        CellLight::from_packed(first),
        CellLight::from_packed(second),
    );
    VertexLight::of_levels(CellLight {
        block: first.block.max(second.block).max(emission),
        sky: first.sky.max(second.sky),
    })
}

#[cfg(test)]
mod tests {
    use super::{FLUID_FULL, SIDE_CORNERS, drop_steps, side_corner_xz};
    use crate::Scratch;
    use crate::model::fixed;
    use crate::section_mesh::{mesh_world, one_section_world};
    use mcrs_minecraft_core::Direction as Dir;
    use mcrs_minecraft_mesh_block::block::{BlockInfo, Fluid};
    use mcrs_minecraft_mesh_block::cube_face::CubeFace;
    use mcrs_minecraft_mesh_format::pack::FLUID_INSET;
    use mcrs_minecraft_mesh_format::pack::SECTION_SIZE;
    use mcrs_minecraft_mesh_format::pack::{
        FACE_SPRITE, MODEL_STEPS, QUAD_DROP, QUAD_FACE, QUAD_H, QUAD_W,
    };
    use mcrs_minecraft_mesh_format::pass::Pass;

    #[test]
    fn a_fluid_face_rounds_half_up_and_a_side_takes_the_factor_of_the_top() {
        use super::fluid_shade_byte;
        use mcrs_minecraft_core::CardinalLight;
        let order = [Dir::Up, Dir::Down, Dir::North, Dir::East];
        let bytes = |table| order.map(|direction| fluid_shade_byte(table, direction));
        assert_eq!(bytes(CardinalLight::Default), [255, 128, 204, 153]);
        assert_eq!(bytes(CardinalLight::Nether), [230, 230, 184, 138]);
    }

    fn water(amount: u8) -> Fluid {
        Fluid {
            lava: false,
            amount,
            still: 0,
            flow: 0,
            overlay: None,
        }
    }

    const WATER: u16 = 1;
    const GLASS: u16 = 2;

    fn catalog() -> Vec<BlockInfo> {
        (0..3).map(|_| BlockInfo::default()).collect()
    }

    #[test]
    fn the_two_fluid_paths_put_a_surface_in_the_same_place() {
        for ninths in 0..=FLUID_FULL {
            let merged = MODEL_STEPS - f32::from(drop_steps(ninths));
            let model = fixed(f32::from(ninths) / f32::from(FLUID_FULL)) as f32 - fixed(0.0) as f32;
            assert_eq!(
                merged, model,
                "{ninths} ninths of a block lands in two places"
            );
        }
    }

    #[test]
    fn fluid_sides_take_their_corner_pair_and_inset_towards_the_block() {
        const NW: usize = 0;
        const SW: usize = 1;
        const SE: usize = 2;
        const NE: usize = 3;
        let i = FLUID_INSET;
        let sides = [
            (NW, NE, [0.0, i], [1.0, i]),
            (SE, SW, [1.0, 1.0 - i], [0.0, 1.0 - i]),
            (SW, NW, [i, 1.0], [i, 0.0]),
            (NE, SE, [1.0 - i, 0.0], [1.0 - i, 1.0]),
        ];
        for (side, (c0, c1, xz0, xz1)) in sides.into_iter().enumerate() {
            let face = side + 2;
            assert_eq!(SIDE_CORNERS[side], [c0, c1], "face {face} corner pair");
            assert_eq!(side_corner_xz(face, c0), xz0, "face {face} first corner");
            assert_eq!(side_corner_xz(face, c1), xz1, "face {face} second corner");
        }
    }

    #[test]
    fn a_flat_sea_merges_into_one_quad_a_ninth_below_the_block_top() {
        let world = one_section_world(|_, _, _| WATER);
        let mut blocks = catalog();
        blocks[WATER as usize].fluid = Some(water(8));

        let mut scratch = Scratch::new();
        let batch = mesh_world(&world, &blocks, &[[0, 0, 0]], &mut scratch);
        let models = batch.model_quads();
        let mut surfaces = Vec::new();
        for quad in &batch.greedy {
            if QUAD_FACE.get(u64::from(quad[QUAD_FACE.word as usize])) == 1 {
                surfaces.push((
                    QUAD_W.get(u64::from(quad[QUAD_W.word as usize])) + 1,
                    QUAD_H.get(u64::from(quad[QUAD_H.word as usize])) + 1,
                    QUAD_DROP.get(u64::from(quad[QUAD_DROP.word as usize])),
                ));
            }
        }

        let interior = SECTION_SIZE as u64 - 2;
        assert_eq!(
            surfaces,
            [(interior, interior, u64::from(drop_steps(8)))],
            "a flat sea did not come out as a single sunk quad"
        );
        assert!(
            models > 0,
            "the rim of the sea slopes away and has to be modelled"
        );
    }

    #[test]
    fn a_waterlogged_block_hides_the_fluid_faces_it_covers() {
        let upward = |sturdy: u8| {
            const SLAB: u16 = 1;
            let world = one_section_world(|_, _, _| SLAB);
            let mut blocks = catalog();
            blocks[SLAB as usize].sturdy = sturdy;
            blocks[SLAB as usize].fluid = Some(water(8));

            let mut scratch = Scratch::new();
            mesh_world(&world, &blocks, &[[0, 0, 0]], &mut scratch)
                .greedy
                .iter()
                .filter(|quad| {
                    QUAD_FACE.get(u64::from(quad[QUAD_FACE.word as usize])) == Dir::Up as u64
                })
                .count()
        };

        assert_eq!(upward(0), 1, "open water shows its surface");
        assert_eq!(
            upward(1 << Dir::Up as u8),
            0,
            "a block that closes its own top must hide the water under it"
        );
    }

    #[test]
    fn water_against_glass_takes_the_overlay_texture() {
        let world = one_section_world(|x, _, _| if x < 8 { WATER } else { GLASS });

        let mut blocks = catalog();
        blocks[WATER as usize].fluid = Some(Fluid {
            still: 2,
            flow: 3,
            overlay: Some(4),
            ..water(8)
        });
        blocks[GLASS as usize].cube = Some(
            [CubeFace {
                sprite: 1,
                pass: Pass::Translucent as u8,
                tint: mcrs_minecraft_mesh_format::tint::Tint::None,
                emission: 0,
                uv: mcrs_minecraft_mesh_block::uv_orientation::UvOrientation::default(),
            }; 6],
        );

        let mut scratch = Scratch::new();
        let mut sprites = [0usize; 5];
        for attr in &mesh_world(&world, &blocks, &[[0, 0, 0]], &mut scratch).faces {
            sprites[FACE_SPRITE.get(u64::from(attr[FACE_SPRITE.word as usize])) as usize] += 1;
        }

        assert_eq!(
            sprites[4],
            (SECTION_SIZE - 1) * SECTION_SIZE,
            "the water did not meet the glass with its overlay"
        );
        assert!(
            sprites[3] > 0,
            "water away from the glass keeps the flowing texture"
        );
    }
}
