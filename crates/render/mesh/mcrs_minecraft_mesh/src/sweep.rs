use crate::quad_sink::axis_mut;
use mcrs_minecraft_mesh_block::block::face_axes;
use mcrs_minecraft_mesh_format::pack::SECTION_SIZE;
use mcrs_minecraft_mesh_format::pack::{
    QUAD_DROP, QUAD_FACE, QUAD_FACE_BASE, QUAD_FLUID, QUAD_H, QUAD_W, QUAD_WORDS, QUAD_X, QUAD_Y,
    QUAD_Z,
};

pub(super) const PASS_KEY_BITS: u8 = 2;
pub(super) const PASS_KEY: u8 = (1 << PASS_KEY_BITS) - 1;
pub(super) const FLUID_KEY: u8 = 1 << 7;

#[inline]
fn quad_anchor(face: usize, n: usize, gu: usize, gv: usize) -> [i32; 3] {
    let [n_axis, n_positive, u_axis, u_positive, v_axis, v_positive] = face_axes(face);
    let mut local = [0i32; 3];
    *axis_mut(&mut local, n_axis) = n as i32 + if n_positive == 1 { 1 } else { 0 };
    *axis_mut(&mut local, u_axis) = if u_positive == 1 {
        gu as i32
    } else {
        SECTION_SIZE as i32 - gu as i32
    };
    *axis_mut(&mut local, v_axis) = if v_positive == 1 {
        gv as i32
    } else {
        SECTION_SIZE as i32 - gv as i32
    };
    local
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::too_many_arguments,
        reason = "independent inputs of one packed quad"
    )
)]
#[inline]
pub(super) fn pack_quad(
    face: usize,
    n: usize,
    gu: usize,
    gv: usize,
    w: usize,
    h: usize,
    face_base: u32,
    drop: u8,
    fluid: bool,
) -> [u32; QUAD_WORDS] {
    let anchor = quad_anchor(face, n, gu, gv);
    let mut words = [0u32; QUAD_WORDS];
    QUAD_DROP.set(&mut words, u64::from(drop));
    QUAD_FLUID.set(&mut words, u64::from(fluid));
    QUAD_X.set(&mut words, anchor[0] as u64);
    QUAD_Y.set(&mut words, anchor[1] as u64);
    QUAD_Z.set(&mut words, anchor[2] as u64);
    QUAD_FACE.set(&mut words, face as u64);
    QUAD_W.set(&mut words, w as u64 - 1);
    QUAD_H.set(&mut words, h as u64 - 1);
    QUAD_FACE_BASE.set(&mut words, u64::from(face_base));
    words
}

#[cfg(test)]
mod tests {
    use super::{pack_quad, quad_anchor};
    use crate::Scratch;
    use crate::section_mesh::{mesh_world, one_section_world};
    use mcrs_minecraft_mesh_block::block::BlockInfo;
    use mcrs_minecraft_mesh_block::cube_face::CubeFace;
    use mcrs_minecraft_mesh_format::pack::{
        FACE_SPRITE, QUAD_FACE, QUAD_FACE_BASE, QUAD_H, QUAD_W, QUAD_X, QUAD_Y, QUAD_Z,
    };
    use mcrs_minecraft_mesh_format::pass::Pass;

    #[test]
    fn the_face_runs_of_a_batch_tile_it_exactly() {
        const TEST_BLOCK: u16 = 37;
        let world = one_section_world(|_, _, _| TEST_BLOCK);
        let mut blocks: Vec<BlockInfo> = (0..=TEST_BLOCK).map(|_| BlockInfo::default()).collect();
        blocks[TEST_BLOCK as usize].cube = Some(
            [CubeFace {
                sprite: 263,
                pass: Pass::Solid as u8,
                tint: mcrs_minecraft_mesh_format::tint::Tint::None,
                emission: 0,
                uv: mcrs_minecraft_mesh_block::uv_orientation::UvOrientation::IDENTITY,
            }; 6],
        );
        blocks[TEST_BLOCK as usize].occludes = true;

        let mut scratch = Scratch::new();
        let batch = mesh_world(&world, &blocks, &[[0, 0, 0]], &mut scratch);
        let mut runs: Vec<(u64, u64)> = batch
            .greedy
            .iter()
            .enumerate()
            .map(|(index, quad)| {
                let slot = batch.quad_section[index] as usize;
                (
                    u64::from(batch.face_base[slot])
                        + QUAD_FACE_BASE.get(u64::from(quad[QUAD_FACE_BASE.word as usize])),
                    (QUAD_W.get(u64::from(quad[QUAD_W.word as usize])) + 1)
                        * (QUAD_H.get(u64::from(quad[QUAD_H.word as usize])) + 1),
                )
            })
            .collect();
        runs.sort_unstable();
        let mut at = 0u64;
        for (base, len) in runs {
            assert_eq!(
                base, at,
                "a face run does not start where the last one ended"
            );
            at += len;
        }
        assert_eq!(
            at as usize,
            batch.faces.len(),
            "the runs leave the buffer uncovered"
        );
        for attr in &batch.faces {
            assert_eq!(
                FACE_SPRITE.get(u64::from(attr[FACE_SPRITE.word as usize])),
                263,
                "sprite"
            );
        }
        let quads = batch.greedy.len();
        assert_eq!(
            quads, 6,
            "a lone solid section is six merged faces, one per side"
        );
    }

    #[test]
    fn a_packed_quad_round_trips_every_field() {
        let words = pack_quad(3, 9, 3, 7, 12, 16, 24_575, 0, false);
        let anchor = quad_anchor(3, 9, 3, 7);
        assert_eq!(
            QUAD_X.get(u64::from(words[QUAD_X.word as usize])),
            anchor[0] as u64,
            "x"
        );
        assert_eq!(
            QUAD_Y.get(u64::from(words[QUAD_Y.word as usize])),
            anchor[1] as u64,
            "y"
        );
        assert_eq!(
            QUAD_Z.get(u64::from(words[QUAD_Z.word as usize])),
            anchor[2] as u64,
            "z"
        );
        assert_eq!(
            QUAD_FACE.get(u64::from(words[QUAD_FACE.word as usize])),
            3,
            "face"
        );
        assert_eq!(
            QUAD_W.get(u64::from(words[QUAD_W.word as usize])) + 1,
            12,
            "w"
        );
        assert_eq!(
            QUAD_H.get(u64::from(words[QUAD_H.word as usize])) + 1,
            16,
            "h"
        );
        assert_eq!(
            QUAD_FACE_BASE.get(u64::from(words[QUAD_FACE_BASE.word as usize])),
            24_575,
            "face base"
        );
    }
}
