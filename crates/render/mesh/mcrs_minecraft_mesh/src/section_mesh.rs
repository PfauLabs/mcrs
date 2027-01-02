use crate::biome_tint::{BiomeTint, BlendLayers, BlockColors};
use crate::cells::{Cells, Section, emits_nothing};
use crate::connectivity::{self, Connectivity};
use crate::fluid::FluidSurfaces;
use crate::model::block_models;
use crate::model_groups::ModelGroups;
use crate::quad_sink::{PendingGroup, Sink, WORDS_PER_QUAD};
use crate::sweep::{FaceSource, Greedy};
use mcrs_minecraft_client_options::BlendRadius;
use mcrs_minecraft_core::CardinalLight;
use mcrs_minecraft_mesh_block::block::BlockInfo;
use mcrs_minecraft_mesh_block::smooth_light::SmoothLight;
use mcrs_minecraft_mesh_format::pack::{FACE_WORDS, QUAD_WORDS, SECTION_SIZE};
use mcrs_minecraft_mesh_format::{DrawKind, Group, SectionDraw};
use mcrs_minecraft_volume::{BiomeVolume, BlockVolume, LightVolume};
use mcrs_voxel::SectionPos;

#[derive(Copy, Clone)]
pub struct MeshTables<'a> {
    pub blocks: &'a [BlockInfo],
    pub biomes: &'a [BiomeTint],
    pub unknown_biome: BiomeTint,
    pub blend_radius: BlendRadius,
}

pub struct SectionMesh {
    pub section: [i32; 3],
    pub greedy: Vec<[u32; QUAD_WORDS]>,
    pub faces: Vec<[u32; FACE_WORDS]>,
    pub palette_faces: u32,
    pub models: Vec<u32>,
    pub groups: Vec<Group>,
    pub draws: [SectionDraw; DrawKind::COUNT],
    pub connectivity: Connectivity,
}

impl SectionMesh {
    pub fn model_quads(&self) -> usize {
        self.models.len() / WORDS_PER_QUAD
    }
}

pub struct Scratch {
    cells: Cells,
    fluids: FluidSurfaces,
    greedy: Greedy,
    models: ModelGroups,
    blend: BlendLayers,
    output: OutputSizes,
}

#[derive(Copy, Clone, Default)]
struct OutputSizes {
    greedy: usize,
    models: usize,
    groups: usize,
}

impl Default for Scratch {
    fn default() -> Self {
        Self::new()
    }
}

impl Scratch {
    pub(crate) fn new() -> Self {
        Self {
            cells: Cells::new(),
            fluids: FluidSurfaces::new(),
            greedy: Greedy::new(),
            models: ModelGroups::default(),
            blend: BlendLayers::new(),
            output: OutputSizes::default(),
        }
    }

    pub fn mesh_section(
        &mut self,
        world: &(impl BlockVolume + LightVolume + BiomeVolume),
        MeshTables {
            blocks: catalog,
            biomes,
            unknown_biome,
            blend_radius,
        }: MeshTables,
        section: [i32; 3],
        slot: u32,
        smooth_light: SmoothLight,
        shade: CardinalLight,
    ) -> SectionMesh {
        if emits_nothing(world, catalog, section) {
            return SectionMesh {
                section,
                greedy: Vec::new(),
                faces: Vec::new(),
                palette_faces: 0,
                models: Vec::new(),
                groups: Vec::new(),
                draws: [SectionDraw::default(); DrawKind::COUNT],
                connectivity: connectivity::OPEN,
            };
        }
        self.cells
            .load(world, catalog, section.map(|n| n * SECTION_SIZE as i32));

        let hint = self.output;
        let mut sink = Sink {
            greedy: Vec::with_capacity(hint.greedy),
            models: Vec::with_capacity(hint.models),
            groups: Vec::with_capacity(hint.groups),
            slot,
        };

        let section_at = SectionPos::new(section[0], section[1], section[2]);
        let input = Section {
            cells: &self.cells,
            catalog,
            colors: BlockColors::new(world, biomes, unknown_biome, blend_radius, section_at),
            smooth_light,
            shade,
        };
        self.greedy.clear();
        self.blend.clear();
        self.models.clear();
        self.fluids.find(&self.cells);
        for face in 0..6 {
            self.greedy
                .sweep(&input, &mut self.blend, &mut sink, FaceSource::Cubes, face);
        }
        self.greedy
            .sweep_fluids(&input, &mut self.blend, &mut sink, &self.fluids);

        block_models(&input, &mut self.blend, &mut self.models);
        self.fluids
            .models(&input, &mut self.blend, &mut self.models);
        self.models.emit(&mut sink);

        let mut groups = Vec::with_capacity(sink.groups.len());
        let mut draws = [SectionDraw::default(); DrawKind::COUNT];
        for (&kind, draw) in DrawKind::ALL.iter().zip(&mut draws) {
            let first = groups.len();
            let mut quads = 0u32;
            for &PendingGroup { kind: from, group } in &sink.groups {
                if from == kind {
                    quads += group.quad_count;
                    groups.push(group);
                }
            }
            *draw = SectionDraw {
                group_count: (groups.len() - first) as u32,
                quad_count: quads,
            };
        }

        self.output = OutputSizes {
            greedy: sink.greedy.len(),
            models: sink.models.len(),
            groups: sink.groups.len(),
        };
        SectionMesh {
            section,
            greedy: sink.greedy,
            faces: self.greedy.faces(),
            palette_faces: self.greedy.palette_faces() as u32,
            models: sink.models,
            groups,
            draws,
            connectivity: connectivity::connectivity(&self.cells.occludes),
        }
    }
}

#[cfg(test)]
pub fn one_section_world(pick: impl Fn(usize, usize, usize) -> u16) -> OneSection {
    let mut blocks =
        Box::new([mcrs_voxel::BlockStateId::AIR; mcrs_minecraft_mesh_format::pack::SECTION_VOLUME]);
    for y in 0..SECTION_SIZE {
        for z in 0..SECTION_SIZE {
            for x in 0..SECTION_SIZE {
                let state = mcrs_voxel::BlockStateId::checked(pick(x, y, z), 1 << 16);
                blocks[(y * SECTION_SIZE + z) * SECTION_SIZE + x] =
                    state.unwrap_or(mcrs_voxel::BlockStateId::AIR);
            }
        }
    }
    OneSection {
        blocks,
        biome: |_| 0,
    }
}

#[cfg(test)]
pub struct OneSection {
    blocks: Box<[mcrs_voxel::BlockStateId; mcrs_minecraft_mesh_format::pack::SECTION_VOLUME]>,
    biome: fn(mcrs_voxel::BlockPos) -> u16,
}

#[cfg(test)]
impl BiomeVolume for OneSection {
    fn biome_at(
        &self,
        at: mcrs_voxel::BlockPos,
    ) -> Result<u16, mcrs_minecraft_volume::Unavailable> {
        Ok((self.biome)(at))
    }
}

#[cfg(test)]
impl mcrs_minecraft_volume::Volume for OneSection {
    fn bounds(&self) -> mcrs_voxel::BoundingBox {
        mcrs_voxel::SectionPos::new(0, 0, 0).blocks()
    }

    fn access(&self, at: mcrs_voxel::SectionPos) -> mcrs_minecraft_volume::Access {
        if at == mcrs_voxel::SectionPos::new(0, 0, 0) {
            mcrs_minecraft_volume::Access::Read
        } else {
            mcrs_minecraft_volume::Access::Outside
        }
    }
}

#[cfg(test)]
impl BlockVolume for OneSection {
    type Section<'a> = mcrs_minecraft_volume::DenseSection<'a>;

    fn section(
        &self,
        at: mcrs_voxel::SectionPos,
    ) -> Result<Self::Section<'_>, mcrs_minecraft_volume::Unavailable> {
        mcrs_minecraft_volume::Volume::access(self, at).check_read()?;
        Ok(mcrs_minecraft_volume::DenseSection(&self.blocks))
    }
}

#[cfg(test)]
impl LightVolume for OneSection {
    fn light(&self, at: mcrs_voxel::BlockPos) -> Result<u8, mcrs_minecraft_volume::Unavailable> {
        let at = mcrs_voxel::SectionPos::from(at);
        Ok(if at.x != 0 || at.z != 0 || at.y > 1 {
            0x0f
        } else {
            0
        })
    }
}

#[cfg(test)]
pub struct Batch {
    pub greedy: Vec<[u32; QUAD_WORDS]>,
    pub faces: Vec<[u32; FACE_WORDS]>,
    pub face_base: Vec<u32>,
    pub quad_section: Vec<u32>,
    pub models: Vec<u32>,
}

#[cfg(test)]
impl Batch {
    pub fn model_quads(&self) -> usize {
        self.models.len() / WORDS_PER_QUAD
    }
}

#[cfg(test)]
fn blocks_only(blocks: &[BlockInfo]) -> MeshTables<'_> {
    MeshTables {
        blocks,
        biomes: &[],
        unknown_biome: BiomeTint {
            grass: crate::biome_tint::Grass::Color(mcrs_minecraft_mesh_format::tint::WHITE),
            foliage: mcrs_minecraft_mesh_format::tint::WHITE,
            dry_foliage: mcrs_minecraft_mesh_format::tint::WHITE,
            water: mcrs_minecraft_mesh_format::tint::WHITE,
        },
        blend_radius: BlendRadius::default(),
    }
}

#[cfg(test)]
pub fn mesh_world(
    world: &(impl BlockVolume + LightVolume + BiomeVolume),
    catalog: &[BlockInfo],
    sections: &[[i32; 3]],
    scratch: &mut Scratch,
) -> Batch {
    let mut batch = Batch {
        greedy: Vec::new(),
        faces: Vec::new(),
        face_base: Vec::new(),
        quad_section: Vec::new(),
        models: Vec::new(),
    };
    for &section in sections {
        let slot = batch.face_base.len() as u32;
        let mesh = scratch.mesh_section(
            world,
            blocks_only(catalog),
            section,
            slot,
            SmoothLight::On,
            CardinalLight::Default,
        );
        batch.greedy.extend_from_slice(&mesh.greedy);
        batch.quad_section.resize(batch.greedy.len(), slot);
        batch.models.extend_from_slice(&mesh.models);
        batch
            .face_base
            .push(batch.faces.len() as u32 + mesh.palette_faces);
        batch.faces.extend_from_slice(&mesh.faces);
    }
    batch
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::biome_tint::Grass;
    use glam::Vec3;
    use mcrs_minecraft_mesh_block::block::{TintPosition, face_axes};
    use mcrs_minecraft_mesh_block::cube_face::CubeFace;
    use mcrs_minecraft_mesh_block::model_quad::ModelQuad;
    use mcrs_minecraft_mesh_format::QuadFormat;
    use mcrs_minecraft_mesh_format::pack::{
        BOUNDS_HI_X, BOUNDS_HI_Y, BOUNDS_HI_Z, BOUNDS_LO_X, BOUNDS_LO_Y, BOUNDS_LO_Z, FACE_TINT,
        Field, GROUP_QUADS, MODEL_OVERHANG, MODEL_TINT, MODEL_TINT_HIGH, QUAD_FACE, QUAD_FACE_BASE,
        QUAD_X, QUAD_Y, QUAD_Z,
    };
    use mcrs_minecraft_mesh_format::pass::Pass;
    use mcrs_minecraft_mesh_format::tint::{Tint, WHITE};

    #[test]
    fn a_reused_scratch_meshes_a_section_exactly_as_a_fresh_one_does() {
        const STONE: u16 = 1;
        const BUSH: u16 = 2;
        let mut catalog: Vec<BlockInfo> = (0..3).map(|_| BlockInfo::default()).collect();
        catalog[STONE as usize].cube = Some(
            [CubeFace {
                sprite: 1,
                pass: Pass::Solid as u8,
                tint: mcrs_minecraft_mesh_format::tint::Tint::None,
                emission: 0,
                uv: mcrs_minecraft_mesh_block::uv_orientation::UvOrientation::default(),
            }; 6],
        );
        catalog[STONE as usize].occludes = true;
        catalog[BUSH as usize].quads = vec![ModelQuad {
            positions: [Vec3::ZERO, Vec3::X, Vec3::ONE, Vec3::Y],
            uvs: [[0.0; 2]; 4],
            cull: None,
            facing: mcrs_minecraft_core::Direction::Up,
            face: None,
            sprite: 0,
            pass: Pass::Cutout,
            shade: mcrs_minecraft_mesh_format::face_shade::FaceShade::Factor(1.0),
            tint: mcrs_minecraft_mesh_format::tint::Tint::None,
            emission: 0,
        }];

        let subject = one_section_world(|x, y, z| match (x + y + z) % 4 {
            0 => STONE,
            1 => BUSH,
            _ => 0,
        });
        let other = one_section_world(|x, _, z| if x > z { BUSH } else { STONE });

        let fresh = (Scratch::new()).mesh_section(
            &subject,
            blocks_only(&catalog),
            [0, 0, 0],
            0,
            SmoothLight::On,
            CardinalLight::Default,
        );

        let mut carried = Scratch::new();
        carried.mesh_section(
            &other,
            blocks_only(&catalog),
            [0, 0, 0],
            0,
            SmoothLight::On,
            CardinalLight::Default,
        );
        let again = carried.mesh_section(
            &subject,
            blocks_only(&catalog),
            [0, 0, 0],
            0,
            SmoothLight::On,
            CardinalLight::Default,
        );

        assert_eq!(fresh.faces, again.faces, "face attributes");
        assert_eq!(fresh.greedy, again.greedy, "greedy quads");
        assert_eq!(fresh.models, again.models, "model vertices");
        assert_eq!(fresh.groups.len(), again.groups.len(), "groups");
        assert_eq!(fresh.connectivity, again.connectivity, "connectivity");
    }

    fn unpack_bounds(bounds: u32) -> ([f32; 3], [f32; 3]) {
        let get = |field: Field<5>| field.get(u64::from(bounds)) as f32 - MODEL_OVERHANG;
        (
            [get(BOUNDS_LO_X), get(BOUNDS_LO_Y), get(BOUNDS_LO_Z)],
            [get(BOUNDS_HI_X), get(BOUNDS_HI_Y), get(BOUNDS_HI_Z)],
        )
    }

    #[test]
    fn a_lone_block_is_boxed_to_its_own_cell() {
        const STONE: u16 = 1;
        const BUSH: u16 = 2;
        let mut catalog: Vec<BlockInfo> = (0..3).map(|_| BlockInfo::default()).collect();
        catalog[STONE as usize].cube = Some(
            [CubeFace {
                sprite: 1,
                pass: Pass::Solid as u8,
                tint: mcrs_minecraft_mesh_format::tint::Tint::None,
                emission: 0,
                uv: mcrs_minecraft_mesh_block::uv_orientation::UvOrientation::default(),
            }; 6],
        );
        catalog[STONE as usize].occludes = true;
        catalog[BUSH as usize].quads = vec![ModelQuad {
            positions: [Vec3::ZERO, Vec3::X, Vec3::ONE, Vec3::Y],
            uvs: [[0.0; 2]; 4],
            cull: None,
            facing: mcrs_minecraft_core::Direction::Up,
            face: None,
            sprite: 0,
            pass: Pass::Cutout,
            shade: mcrs_minecraft_mesh_format::face_shade::FaceShade::Factor(1.0),
            tint: mcrs_minecraft_mesh_format::tint::Tint::None,
            emission: 0,
        }];

        for (at, state) in [([3, 4, 5], STONE), ([15, 0, 9], STONE), ([7, 12, 0], BUSH)] {
            let world = one_section_world(|x, y, z| if [x, y, z] == at { state } else { 0 });
            let mesh = (Scratch::new()).mesh_section(
                &world,
                blocks_only(&catalog),
                [0, 0, 0],
                0,
                SmoothLight::On,
                CardinalLight::Default,
            );
            assert!(!mesh.groups.is_empty());
            let cell = at.map(|n| n as f32);
            for group in &mesh.groups {
                let (lo, hi) = unpack_bounds(group.bounds);
                for axis in 0..3 {
                    assert!(
                        lo[axis] >= cell[axis] && hi[axis] <= cell[axis] + 1.0,
                        "a group of the block at {at:?} is boxed {lo:?}..{hi:?}"
                    );
                    assert!(lo[axis] <= hi[axis]);
                }
            }
        }
    }

    #[test]
    fn a_long_run_of_quads_is_split_into_groups_no_larger_than_the_cap() {
        const BUSH: u16 = 2;
        let mut catalog: Vec<BlockInfo> = (0..3).map(|_| BlockInfo::default()).collect();
        catalog[BUSH as usize].quads = vec![ModelQuad {
            positions: [Vec3::ZERO, Vec3::X, Vec3::ONE, Vec3::Y],
            uvs: [[0.0; 2]; 4],
            cull: None,
            facing: mcrs_minecraft_core::Direction::Up,
            face: None,
            sprite: 0,
            pass: Pass::Cutout,
            shade: mcrs_minecraft_mesh_format::face_shade::FaceShade::Factor(1.0),
            tint: mcrs_minecraft_mesh_format::tint::Tint::None,
            emission: 0,
        }];
        let world = one_section_world(|_, y, _| if y == 0 { BUSH } else { 0 });
        let mesh = (Scratch::new()).mesh_section(
            &world,
            blocks_only(&catalog),
            [0, 0, 0],
            0,
            SmoothLight::On,
            CardinalLight::Default,
        );
        assert_eq!(mesh.model_quads(), SECTION_SIZE * SECTION_SIZE);
        assert!(
            mesh.groups
                .iter()
                .all(|group| group.quad_count as usize <= GROUP_QUADS)
        );
    }

    #[test]
    fn a_field_of_snow_is_one_lowered_top_over_hidden_ground() {
        use mcrs_minecraft_mesh_block::block::FaceShapes;
        use mcrs_minecraft_mesh_format::pack::QUAD_DROP;
        const STONE: u16 = 1;
        const SNOW: u16 = 2;
        let face = |sprite| CubeFace {
            sprite,
            pass: Pass::Solid as u8,
            tint: mcrs_minecraft_mesh_format::tint::Tint::None,
            emission: 0,
            uv: mcrs_minecraft_mesh_block::uv_orientation::UvOrientation::default(),
        };
        let mut catalog: Vec<BlockInfo> = (0..3).map(|_| BlockInfo::default()).collect();
        catalog[STONE as usize].cube = Some([face(1); 6]);
        catalog[STONE as usize].occludes = true;
        catalog[STONE as usize].faces = Some(Box::new(FaceShapes {
            outer: [[u16::MAX; 16]; 6],
            inner: [[u16::MAX; 16]; 6],
        }));
        let mut sides = [[0u16; 16]; 6];
        sides[0] = [u16::MAX; 16];
        for (side, rows) in sides.iter_mut().enumerate().skip(2) {
            let rows_are_height = side >= 4;
            for (row, covered) in rows.iter_mut().enumerate() {
                *covered = if rows_are_height {
                    if row < 2 { u16::MAX } else { 0 }
                } else {
                    0b11
                };
            }
        }
        catalog[SNOW as usize].cube = Some([face(2); 6]);
        catalog[SNOW as usize].drop = 28;
        catalog[SNOW as usize].faces = Some(Box::new(FaceShapes {
            outer: sides,
            inner: sides,
        }));
        catalog[SNOW as usize].ambient_occlusion = true;

        let world = one_section_world(|_, y, _| match y {
            0 => STONE,
            1 => SNOW,
            _ => 0,
        });
        let mesh = (Scratch::new()).mesh_section(
            &world,
            blocks_only(&catalog),
            [0, 0, 0],
            0,
            SmoothLight::On,
            CardinalLight::Default,
        );
        let tops: Vec<_> = mesh
            .greedy
            .iter()
            .filter(|quad| QUAD_FACE.get(u64::from(quad[QUAD_FACE.word as usize])) == 1)
            .collect();
        assert_eq!(
            tops.len(),
            1,
            "the snow tops merge and the stone under them is hidden"
        );
        assert_eq!(
            QUAD_DROP.get(u64::from(tops[0][QUAD_DROP.word as usize])),
            28
        );
    }

    #[test]
    fn the_groups_of_a_section_tile_the_quads_of_that_section() {
        const STONE: u16 = 1;
        const BUSH: u16 = 2;
        let world = one_section_world(|x, _, _| if x < 8 { STONE } else { BUSH });

        let mut catalog: Vec<BlockInfo> = (0..3).map(|_| BlockInfo::default()).collect();
        catalog[STONE as usize].cube = Some(
            [CubeFace {
                sprite: 1,
                pass: Pass::Solid as u8,
                tint: mcrs_minecraft_mesh_format::tint::Tint::None,
                emission: 0,
                uv: mcrs_minecraft_mesh_block::uv_orientation::UvOrientation::default(),
            }; 6],
        );
        catalog[STONE as usize].occludes = true;
        catalog[BUSH as usize].quads = vec![ModelQuad {
            positions: [Vec3::ZERO, Vec3::X, Vec3::ONE, Vec3::Y],
            uvs: [[0.0; 2]; 4],
            cull: None,
            facing: mcrs_minecraft_core::Direction::Up,
            face: None,
            sprite: 0,
            pass: Pass::Cutout,
            shade: mcrs_minecraft_mesh_format::face_shade::FaceShade::Factor(1.0),
            tint: mcrs_minecraft_mesh_format::tint::Tint::None,
            emission: 0,
        }];

        let mut scratch = Scratch::new();
        let mesh = scratch.mesh_section(
            &world,
            blocks_only(&catalog),
            [0, 0, 0],
            0,
            SmoothLight::On,
            CardinalLight::Default,
        );

        assert!(
            mesh.draws[0].quad_count > 0 && mesh.draws[3].quad_count > 0,
            "the fixture has to reach both a greedy and a model bucket"
        );
        let mut at = 0usize;
        for (draw, &kind) in mesh.draws.iter().zip(&DrawKind::ALL) {
            let run = draw.group_count as usize;
            let held = &mesh.groups[at..at + run];
            at += run;
            let mut quads = 0u32;
            let mut covered = 0u32;
            for group in held {
                assert_eq!(group.quad_base, covered, "{} leaves a hole", kind.label());
                quads += group.quad_count;
                covered += group.quad_count;
            }
            assert_eq!(quads, draw.quad_count);
            let total = match kind.format {
                QuadFormat::Model => mesh.model_quads(),
                QuadFormat::Greedy => mesh.greedy.len(),
            };
            assert!(
                covered as usize <= total,
                "{} names more quads than the section holds",
                kind.label()
            );
        }
        assert_eq!(at, mesh.groups.len(), "a group belongs to no bucket");
    }

    fn quad(tint: Tint) -> ModelQuad {
        ModelQuad {
            positions: [Vec3::ZERO, Vec3::X, Vec3::ONE, Vec3::Y],
            uvs: [[0.0; 2]; 4],
            cull: None,
            facing: mcrs_minecraft_core::Direction::Up,
            face: None,
            sprite: 0,
            pass: Pass::Cutout,
            shade: mcrs_minecraft_mesh_format::face_shade::FaceShade::Factor(1.0),
            tint,
            emission: 0,
        }
    }

    #[test]
    fn a_face_and_a_model_take_the_colour_of_the_biome_at_their_own_block() {
        const LOW: i32 = 2;
        const HIGH: i32 = 12;
        const BIOMES: [BiomeTint; 2] = [
            BiomeTint {
                grass: Grass::Color(0x123456),
                foliage: 0x234567,
                dry_foliage: 0x345678,
                water: 0x456789,
            },
            BiomeTint {
                grass: Grass::Color(0xfedcba),
                foliage: 0xedcba9,
                dry_foliage: 0xdcba98,
                water: 0xcba987,
            },
        ];
        let mut world = one_section_world(|x, y, z| match (x, y, z) {
            (3, 2 | 12, 3) => 1,
            (5, 7, 5) => 2,
            (5, 8, 5) => 3,
            _ => 0,
        });
        world.biome = |at| u16::from(at.y >= 8);

        for (tint, colors) in [
            (Tint::None, [WHITE, WHITE]),
            (Tint::Grass, [0x123456, 0xfedcba]),
            (Tint::Foliage, [0x234567, 0xedcba9]),
            (Tint::DryFoliage, [0x345678, 0xdcba98]),
            (Tint::Water, [0x456789, 0xcba987]),
            (Tint::LILY_PAD, [0x208030, 0x208030]),
        ] {
            let block = BlockInfo {
                cube: Some(
                    [CubeFace {
                        sprite: 1,
                        pass: Pass::Solid as u8,
                        tint,
                        emission: 0,
                        uv: mcrs_minecraft_mesh_block::uv_orientation::UvOrientation::default(),
                    }; 6],
                ),
                quads: vec![quad(tint)],
                ..BlockInfo::default()
            };
            let [lower, upper] =
                [TintPosition::Own, TintPosition::Below].map(|tint_position| BlockInfo {
                    quads: block.quads.clone(),
                    tint_position,
                    ..BlockInfo::default()
                });
            let mesh = Scratch::new().mesh_section(
                &world,
                MeshTables {
                    blocks: &[BlockInfo::default(), block, lower, upper],
                    biomes: &BIOMES,
                    unknown_biome: BIOMES[0],
                    blend_radius: BlendRadius::default(),
                },
                [0, 0, 0],
                0,
                SmoothLight::On,
                CardinalLight::Default,
            );

            let mut tops: Vec<(u64, u32)> = mesh
                .greedy
                .iter()
                .filter(|quad| QUAD_FACE.get(u64::from(quad[QUAD_FACE.word as usize])) == 1)
                .map(|quad| {
                    (
                        QUAD_Y.get(u64::from(quad[QUAD_Y.word as usize])),
                        face_color(&mesh, quad),
                    )
                })
                .collect();
            tops.sort_unstable();
            assert_eq!(
                tops,
                [(LOW as u64 + 1, colors[0]), (HIGH as u64 + 1, colors[1])],
                "the cube faces of {tint:?}"
            );
            let models: Vec<u32> = mesh
                .models
                .as_chunks::<WORDS_PER_QUAD>()
                .0
                .iter()
                .map(model_color)
                .collect();
            let [low, high] = colors;
            assert_eq!(
                models,
                [low, low, low, high],
                "the model quads of {tint:?}, with a plant across the border between two blocks"
            );
        }
    }

    #[test]
    fn each_face_of_a_section_of_many_colours_finds_the_colour_of_its_own_block() {
        const STONE: u16 = 1;
        fn biome(x: i32, y: i32, z: i32) -> u16 {
            ((x + 16 * z + 37 * y) % 256) as u16
        }
        let colour = |biome: u16| 0x10000 + u32::from(biome);
        let biomes: Vec<BiomeTint> = (0..256)
            .map(|index| BiomeTint {
                grass: Grass::Color(colour(index)),
                foliage: WHITE,
                dry_foliage: WHITE,
                water: WHITE,
            })
            .collect();
        let mut world = one_section_world(|x, y, z| if (x + y + z) % 2 == 0 { STONE } else { 0 });
        world.biome = |at| biome(at.x, at.y, at.z);
        let stone = BlockInfo {
            cube: Some(
                [CubeFace {
                    sprite: 1,
                    pass: Pass::Solid as u8,
                    tint: Tint::Grass,
                    emission: 0,
                    uv: mcrs_minecraft_mesh_block::uv_orientation::UvOrientation::default(),
                }; 6],
            ),
            occludes: true,
            ..BlockInfo::default()
        };
        let mesh = Scratch::new().mesh_section(
            &world,
            MeshTables {
                blocks: &[BlockInfo::default(), stone],
                biomes: &biomes,
                unknown_biome: biomes[0],
                blend_radius: BlendRadius::try_from(0).unwrap(),
            },
            [0, 0, 0],
            0,
            SmoothLight::On,
            CardinalLight::Default,
        );

        assert_eq!(mesh.greedy.len(), 6 * SECTION_SIZE.pow(3) / 2);
        let wrong: Vec<_> = mesh
            .greedy
            .iter()
            .filter_map(|quad| {
                let get = |field: Field<5>| field.get(u64::from(quad[field.word as usize])) as i32;
                let face = QUAD_FACE.get(u64::from(quad[QUAD_FACE.word as usize]));
                let [n, n_positive, u, u_positive, v, v_positive] = face_axes(face as usize);
                let mut block = [get(QUAD_X), get(QUAD_Y), get(QUAD_Z)];
                block[usize::from(n)] -= i32::from(n_positive);
                block[usize::from(u)] -= 1 - i32::from(u_positive);
                block[usize::from(v)] -= 1 - i32::from(v_positive);
                let [x, y, z] = block;
                let expected = colour(biome(x, y, z));
                let actual = face_color(&mesh, quad);
                (actual != expected).then_some((block, actual, expected))
            })
            .collect();
        assert_eq!(wrong, []);
    }

    fn face_color(mesh: &SectionMesh, quad: &[u32; QUAD_WORDS]) -> u32 {
        let base = mesh.palette_faces as usize;
        let face = QUAD_FACE_BASE.get(u64::from(quad[QUAD_FACE_BASE.word as usize])) as usize;
        let words = mesh.faces[base + face];
        match FACE_TINT.get(u64::from(words[FACE_TINT.word as usize])) as usize {
            0 => WHITE,
            index => mesh.faces.as_flattened()[base * FACE_WORDS - index],
        }
    }

    fn model_color(quad: &[u32; WORDS_PER_QUAD]) -> u32 {
        quad.as_chunks::<{ WORDS_PER_QUAD / 4 }>()
            .0
            .iter()
            .rev()
            .fold(0, |color, vertex| {
                let low = MODEL_TINT.get(u64::from(vertex[MODEL_TINT.word as usize]));
                let high = MODEL_TINT_HIGH.get(u64::from(vertex[MODEL_TINT_HIGH.word as usize]));
                color << 6 | (high << MODEL_TINT.bits() | low) as u32
            })
    }
}
