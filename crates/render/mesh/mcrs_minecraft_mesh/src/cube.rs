use crate::cells::{Section, border_index, cell, front_index};
use crate::sweep::{Face, PASS_KEY_BITS};
use glam::Vec3;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_mesh_block::block::face_direction;
use mcrs_minecraft_mesh_block::smooth_light::{self, LightPath, VertexLight};
use mcrs_minecraft_mesh_format::pack::{
    FACE_AO, FACE_AO_CORNER_BITS, FACE_AO_HIGH, FACE_BLOCK_LIGHT, FACE_LIGHT_CORNER_BITS,
    FACE_SKY_LIGHT, FACE_SPRITE, FACE_UV, FACE_WORDS, MODEL_STEPS, Value,
};

pub(super) fn cube_face<W>(section: &Section<W>, local: [i32; 3], face: usize) -> Option<Face> {
    let cells = section.cells;
    let here_index = border_index(local[0], local[1], local[2]);
    let info = section.block(here_index);
    let (cube, drop) = info.cube_of(cell(&*cells.choices, here_index));
    let cube = cube?;
    let lowered_top = drop != 0 && face == Direction::Up as usize;
    if drop != 0 && face >= 2 {
        return None;
    }
    if !lowered_top && section.hidden(info, local, face) {
        return None;
    }
    if info.self_culls
        && cell(&*cells.states, front_index(local, face)) == cell(&*cells.states, here_index)
    {
        return None;
    }

    let cube = *cube.get(face)?;
    let height = 1.0 - f32::from(drop) / MODEL_STEPS;
    let direction = face_direction(face);
    let positions = smooth_light::corners(direction, Vec3::ZERO, Vec3::new(1.0, height, 1.0));
    let path = LightPath::choose(section.smooth_light, &info.light, info.ambient_occlusion);
    let cull = (!lowered_top).then_some(direction);
    let values = smooth_light::light_quad(path, &positions, direction, cull, |offset| {
        cells.sample(local, offset)
    });
    let ao = values.occlusion.map(ao_code);
    let light = values.light.map(|light| light.with_emission(cube.emission));

    let mut words = [0u32; FACE_WORDS];
    FACE_SPRITE.set(&mut words, cube.sprite.into());
    FACE_UV.set(&mut words, cube.uv.bits());
    set_corners(&mut words, ao, light);
    Some(Face {
        key: cube.pass | drop << PASS_KEY_BITS,
        tint: cube.tint,
        tint_at: [local[0], local[1] - info.tint_position.drop(), local[2]],
        words,
    })
}

fn ao_code(occlusion: f32) -> Value<FACE_AO_CORNER_BITS> {
    let byte = u32::from(smooth_light::shade_byte(occlusion, 1.0));
    debug_assert_eq!(
        (255 - byte) % 51,
        0,
        "{occlusion} is a mean of four shades of 0.2 or 1.0"
    );
    Value::saturating((255 - byte) / 51)
}

fn quarter(level: u8) -> Value<FACE_LIGHT_CORNER_BITS> {
    debug_assert_eq!(
        level % 4,
        0,
        "a face that spans its cell sums four whole levels, so {level} is a multiple of 4"
    );
    Value::saturating(u32::from(level / 4))
}

pub(super) fn set_corners(
    words: &mut [u32; FACE_WORDS],
    ao: [Value<FACE_AO_CORNER_BITS>; 4],
    light: [VertexLight; 4],
) {
    let codes = Value::<{ 4 * FACE_AO_CORNER_BITS }>::of_corners(ao).get();
    FACE_AO.set(words, Value::low_bits_of(codes));
    FACE_AO_HIGH.set(words, Value::low_bits_of(codes >> FACE_AO.bits()));
    FACE_BLOCK_LIGHT.set(
        words,
        Value::of_corners(light.map(|light| quarter(light.block))),
    );
    FACE_SKY_LIGHT.set(
        words,
        Value::of_corners(light.map(|light| quarter(light.sky))),
    );
}
