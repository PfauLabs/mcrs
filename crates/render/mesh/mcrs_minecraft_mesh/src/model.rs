use crate::biome_tint::BlendLayers;
use crate::cells::{Section, border_index, cell};
use crate::model_groups::{ModelGroups, UNGROUPED};
use mcrs_minecraft_mesh_block::smooth_light::{self, LightPath, VertexLight};
use mcrs_minecraft_mesh_format::pack::{
    MODEL_BLOCK_LIGHT, MODEL_OVERHANG, MODEL_SHADE, MODEL_SKY_LIGHT, MODEL_SPRITE, MODEL_STEPS,
    MODEL_TINT, MODEL_TINT_HIGH, MODEL_U, MODEL_V, MODEL_X, MODEL_Y, MODEL_Z, SECTION_SIZE, Value,
};
use mcrs_minecraft_volume::BiomeVolume;

pub(super) struct Quad {
    pub positions: [[f32; 3]; 4],
    pub uvs: [[f32; 2]; 4],
    pub shade: [u8; 4],
    pub light: [VertexLight; 4],
    pub tint: u32,
    pub sprite: u16,
}

pub(super) fn push(out: &mut Vec<u32>, quad: &Quad) {
    let scale = MODEL_U.max() as f32;
    let mut tint = quad.tint;
    for (((&[x, y, z], &[u, v]), light), shade) in quad
        .positions
        .iter()
        .zip(&quad.uvs)
        .zip(quad.light)
        .zip(quad.shade)
    {
        let mut words = [0u32; 3];
        MODEL_X.set(&mut words, fixed(x));
        MODEL_Y.set(&mut words, fixed(y));
        MODEL_Z.set(&mut words, fixed(z));
        MODEL_U.set(
            &mut words,
            Value::saturating((u.clamp(0.0, 1.0) * scale) as u32),
        );
        MODEL_V.set(
            &mut words,
            Value::saturating((v.clamp(0.0, 1.0) * scale) as u32),
        );
        MODEL_TINT.set(&mut words, Value::low_bits_of(tint));
        MODEL_TINT_HIGH.set(&mut words, Value::low_bits_of(tint >> MODEL_TINT.bits()));
        tint >>= MODEL_TINT.bits() + MODEL_TINT_HIGH.bits();
        MODEL_BLOCK_LIGHT.set(&mut words, light.block.into());
        MODEL_SKY_LIGHT.set(&mut words, light.sky.into());
        MODEL_SHADE.set(&mut words, shade.into());
        MODEL_SPRITE.set(&mut words, quad.sprite.into());
        out.extend_from_slice(&words);
    }
}

pub(super) fn block_models(
    section: &Section<impl BiomeVolume>,
    blend: &mut BlendLayers,
    models: &mut ModelGroups,
) {
    for y in 0..SECTION_SIZE as i32 {
        for z in 0..SECTION_SIZE as i32 {
            for x in 0..SECTION_SIZE as i32 {
                block_model(section, blend, models, [x, y, z]);
            }
        }
    }
}

#[inline]
fn block_model(
    section: &Section<impl BiomeVolume>,
    blend: &mut BlendLayers,
    models: &mut ModelGroups,
    at: [i32; 3],
) {
    let [x, y, z] = at;
    let here = border_index(x, y, z);
    let info = section.block(here);
    let mut quads = info
        .quads_of(cell(&*section.cells.choices, here))
        .peekable();
    if quads.peek().is_none() {
        return;
    }

    let path = LightPath::choose(section.smooth_light, &info.light, info.ambient_occlusion);
    let origin = at.map(|along| along as f32);
    for quad in quads {
        if quad
            .cull
            .is_some_and(|cull| section.hidden(info, at, cull as usize))
        {
            continue;
        }
        let face_shade = quad.shade.factor(section.shade);
        let values =
            smooth_light::light_quad(path, &quad.positions, quad.facing, quad.cull, |offset| {
                section.cells.sample(at, offset)
            });
        let group = quad.face.map_or(UNGROUPED, |group| group as usize);
        let Some(out) = models.of_mut(quad.pass).get_mut(group) else {
            continue;
        };
        push(
            out,
            &Quad {
                positions: quad
                    .positions
                    .map(|p| [p.x + origin[0], p.y + origin[1], p.z + origin[2]]),
                uvs: quad.uvs,
                shade: values
                    .occlusion
                    .map(|occlusion| smooth_light::shade_byte(occlusion, face_shade)),
                light: values.light.map(|light| light.with_emission(quad.emission)),
                tint: section
                    .colors
                    .color(blend, quad.tint, [x, y - info.tint_position.drop(), z]),
                sprite: quad.sprite,
            },
        );
    }
}

#[inline]
pub(super) fn fixed(value: f32) -> Value<10> {
    Value::saturating(((value + MODEL_OVERHANG) * MODEL_STEPS).round().max(0.0) as u32)
}

#[cfg(test)]
mod tests {
    use super::fixed;
    use crate::Scratch;
    use crate::section_mesh::{mesh_world, one_section_world};
    use glam::Vec3;
    use mcrs_minecraft_core::Direction;
    use mcrs_minecraft_mesh_block::block::BlockInfo;
    use mcrs_minecraft_mesh_block::model_quad::ModelQuad;
    use mcrs_minecraft_mesh_block::smooth_light::{LightState, corners};
    use mcrs_minecraft_mesh_format::pack::{MODEL_OVERHANG, MODEL_SHADE, MODEL_STEPS};
    use mcrs_minecraft_mesh_format::pack::{SECTION_SIZE, SECTION_VOLUME};
    use mcrs_minecraft_mesh_format::pass::Pass;

    #[test]
    fn the_model_mesher_names_blocks_in_the_worlds_numbering() {
        const TEST_BLOCK: u16 = 37;
        let world = one_section_world(|_, _, _| TEST_BLOCK);

        let mut blocks: Vec<BlockInfo> = (0..=TEST_BLOCK).map(|_| BlockInfo::default()).collect();
        blocks[TEST_BLOCK as usize].quads = vec![ModelQuad {
            positions: [Vec3::ZERO; 4],
            uvs: [[0.0; 2]; 4],
            cull: None,
            facing: Direction::Up,
            face: None,
            sprite: 0,
            pass: Pass::Solid,
            shade: mcrs_minecraft_mesh_format::face_shade::FaceShade::Factor(1.0),
            tint: mcrs_minecraft_mesh_format::tint::Tint::None,
            emission: 0,
        }];

        let mut scratch = Scratch::new();
        let quads = mesh_world(&world, &blocks, &[[0, 0, 0]], &mut scratch).model_quads();
        assert_eq!(
            quads, SECTION_VOLUME,
            "one model quad per block of the one section the fixture fills"
        );
    }

    #[test]
    fn fixed_point_covers_the_overhang_a_model_can_have() {
        assert_eq!(fixed(-2.0).get(), 0);
        assert_eq!(fixed(0.0).get(), 64);
        assert_eq!(fixed(1.0).get(), 96);
        assert_eq!(fixed(0.5).get(), 80);
        let far = SECTION_SIZE as f32 + MODEL_OVERHANG;
        assert_eq!(
            fixed(far).get(),
            ((far + MODEL_OVERHANG) * MODEL_STEPS) as u32,
            "the overhang past the far face has to survive the encoding"
        );
    }

    fn west_face_on_a_floor(ambient_occlusion: bool) -> [u64; 4] {
        const FLOOR: u16 = 1;
        const BLOCK: u16 = 2;
        let world = one_section_world(|x, y, z| match (x, y, z) {
            (8, 1, 8) => BLOCK,
            (6..=10, 0, 6..=10) => FLOOR,
            _ => 0,
        });
        let mut catalog: Vec<BlockInfo> = (0..3).map(|_| BlockInfo::default()).collect();
        let stone = LightState {
            occlusion_shade: 0.2,
            solid_render: true,
            light_dampening: 15,
            full_collision: true,
            emission: 0,
            emissive: false,
        };
        catalog[FLOOR as usize].light = stone;
        catalog[BLOCK as usize].light = stone;
        catalog[BLOCK as usize].ambient_occlusion = ambient_occlusion;
        catalog[BLOCK as usize].quads = vec![ModelQuad {
            positions: corners(Direction::West, Vec3::ZERO, Vec3::ONE),
            uvs: [[0.0; 2]; 4],
            cull: None,
            facing: Direction::West,
            face: None,
            sprite: 0,
            pass: Pass::Solid,
            shade: mcrs_minecraft_mesh_format::face_shade::FaceShade::Factor(0.6),
            tint: mcrs_minecraft_mesh_format::tint::Tint::None,
            emission: 0,
        }];

        let batch = mesh_world(&world, &catalog, &[[0, 0, 0]], &mut Scratch::new());
        assert_eq!(batch.model_quads(), 1);
        std::array::from_fn(|corner| {
            MODEL_SHADE.get(u64::from(
                batch.models[corner * 3..corner * 3 + 3][MODEL_SHADE.word as usize],
            ))
        })
    }

    #[test]
    fn a_model_face_is_occluded_by_the_blocks_around_it_in_the_section() {
        assert_eq!(west_face_on_a_floor(true), [153, 91, 91, 153]);
    }
}
