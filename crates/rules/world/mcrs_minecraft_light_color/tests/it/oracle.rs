use std::collections::{BTreeMap, HashMap};

use crate::common::*;
use mcrs_minecraft_light_color::colors::LightType;
use mcrs_minecraft_light_color::layout::{Emitter, PackedBrick, neighbours, pack, reaching_types};
use mcrs_minecraft_light_color::region::{Palette, Region, section_bricks, section_output};
use mcrs_minecraft_light_color::resolve::{Lanes, resolve};
use mcrs_voxel::{BlockPos, SectionPos};
use proptest::prelude::*;

const CENTRE: SectionPos = SectionPos(glam::IVec3::new(0, 4, 0));

fn resolve_one(levels: &[(LightType, u8)]) -> [u8; 4] {
    let region = Region {
        min: BlockPos::new(0, 0, 0),
        size: 1,
        blocks: Box::new([crate::common::AIR]),
    };
    let palette = Palette {
        types: levels.iter().map(|&(t, _)| t).collect(),
    };
    let lanes = Lanes {
        bytes: levels.len(),
        levels: levels.iter().map(|&(_, level)| level).collect(),
    };
    resolve(&region, &lanes, &palette, &colours(), region.min, 1)[0]
}

fn assert_near(got: [u8; 3], want: [f32; 3]) {
    for (g, w) in got.iter().zip(want) {
        assert!((f32::from(*g) - w).abs() <= 1.0, "{got:?} is not {want:?}");
    }
}

#[test]
fn resolve_mixes_known_colours_by_the_light_weight() {
    let (torch, soul) = (colour(TORCH_TYPE), colour(SOUL_TYPE));
    let mixed = resolve_one(&[(TORCH_TYPE, 10), (SOUL_TYPE, 10)]);
    let mean = [0, 1, 2].map(|i| (f32::from(torch[i]) + f32::from(soul[i])) / 2.0);
    assert_near([mixed[0], mixed[1], mixed[2]], mean);
    assert_eq!(mixed[3], 0);

    assert_eq!(resolve_one(&[(LightType::DEFAULT, 12)]), [0, 0, 0, 255]);

    let half = resolve_one(&[(LightType::DEFAULT, 9), (TORCH_TYPE, 9)]);
    assert!(half[3] == 127 || half[3] == 128, "{half:?}");
    assert_near(
        [half[0], half[1], half[2]],
        torch.map(|c| f32::from(c) / 2.0),
    );

    let brighter = resolve_one(&[(TORCH_TYPE, 15), (SOUL_TYPE, 5)]);
    let distance = |to: [u8; 3]| {
        (0..3)
            .map(|i| u32::from(brighter[i].abs_diff(to[i])))
            .sum::<u32>()
    };
    assert!(
        distance(torch) < distance(soul),
        "{brighter:?} leans to the dimmer light"
    );

    assert_eq!(
        resolve_one(&[(TORCH_TYPE, 0), (LightType::DEFAULT, 0)]),
        [0, 0, 0, 255]
    );
    assert_eq!(resolve_one(&[]), [0, 0, 0, 255]);
}

#[test]
fn every_brick_matches_the_region_edge_costs() {
    let worlds = [
        torch_on_a_floor(CENTRE),
        soul_and_lava_by_a_wall(CENTRE),
        many_types(CENTRE, 40),
        glowstone_among_torches(CENTRE).0,
        unknown_blocks_by_a_torch(CENTRE).0,
        Neighbourhood::air(CENTRE),
    ];
    let (registry, colours) = (registry(), colours());
    for world in &worlds {
        let found = brick_mismatch(CENTRE, world.bounds, &registry, &colours, world);
        assert_eq!(found, None);
    }
}

fn gap_to_output(at: [i32; 3], towards: SectionPos) -> i32 {
    let (min, size) = section_output(SectionPos(glam::IVec3::ZERO));
    let high = min.x + size - 1;
    [towards.x, towards.y, towards.z]
        .into_iter()
        .zip(at)
        .map(|(towards, at)| {
            let cell = at - towards * 16;
            (cell - high).max(min.x - cell).max(0)
        })
        .sum()
}

#[test]
fn a_packed_brick_holds_the_section_bricks() {
    let worlds = [
        torch_on_a_floor(CENTRE),
        soul_and_lava_by_a_wall(CENTRE),
        many_types(CENTRE, 40),
        glowstone_among_torches(CENTRE).0,
        unknown_blocks_by_a_torch(CENTRE).0,
        Neighbourhood::air(CENTRE),
    ];
    let (registry, colours) = (registry(), colours());
    let mut emitting = 0;
    for world in &worlds {
        for section in neighbours(CENTRE) {
            let bricks = section_bricks(section, world.bounds, &registry, &colours, world);
            let packed = pack(&bricks);
            let mut lights: BTreeMap<LightType, u32> = BTreeMap::new();
            for (local, &word) in packed.words.iter().enumerate() {
                let seed = bricks.seeds[local];
                assert_eq!(
                    word & 15,
                    u32::from(bricks.entry[local]),
                    "{section:?} cell {local}"
                );
                assert_eq!(
                    word >> 4 & 7,
                    u32::from(bricks.veto[local]),
                    "{section:?} cell {local}"
                );
                assert_eq!(word >> 7 & 1, 0, "{section:?} cell {local}");
                assert_eq!(
                    word >> 8 & 15,
                    u32::from(seed.emission),
                    "{section:?} cell {local}"
                );
                assert_eq!(word >> 12 & 15, 0, "{section:?} cell {local}");
                assert_eq!(
                    word >> 16,
                    u32::from(seed.light_type.0),
                    "{section:?} cell {local}"
                );
                if seed.emission > 0 {
                    emitting += 1;
                    let at = [local & 15, local >> 8, local >> 4 & 15].map(|c| c as i32);
                    let lit = lights.entry(seed.light_type).or_default();
                    for (i, towards) in neighbours(SectionPos(glam::IVec3::ZERO)).enumerate() {
                        let gap = gap_to_output(at, towards);
                        *lit |= u32::from(gap < i32::from(seed.emission)) << i;
                    }
                }
            }
            let want: Vec<Emitter> = lights
                .into_iter()
                .map(|(light_type, lights)| Emitter { light_type, lights })
                .collect();
            assert_eq!(packed.emitters, want, "{section:?}");
        }
    }
    assert!(emitting > 0);
}

fn check_reach_palette(parts: WorldParts) -> Result<(), TestCaseError> {
    let world = random_world(CENTRE, parts);
    let (registry, colours) = (registry(), colours());
    let packed: HashMap<SectionPos, PackedBrick> = neighbours(CENTRE)
        .map(|s| {
            (
                s,
                pack(&section_bricks(
                    s,
                    world.bounds,
                    &registry,
                    &colours,
                    &world,
                )),
            )
        })
        .collect();
    let reach = reaching_types(CENTRE, |s| packed.get(&s).map(|b| b.emitters.as_slice()));
    let (min, size) = section_output(CENTRE);
    let region = Region::new(min, size, world.bounds, &registry, &world);
    let present = Palette::of(&region, &registry, &colours).types;
    for t in &reach {
        prop_assert!(
            present.contains(t),
            "type {} has no emitter in the region",
            t.0
        );
    }
    for &t in &present {
        if oracle(&world, t).iter().any(|&level| level > 0) {
            prop_assert!(reach.contains(&t), "type {} lights the output", t.0);
        }
    }
    Ok(())
}

#[test]
fn the_reach_palette_follows_the_emitters_of_each_neighbour() -> Result<(), TestCaseError> {
    let mut two_out_of_reach = vec![0; 26];
    two_out_of_reach[21] = 4;
    let cases = [
        (
            two_out_of_reach,
            vec![(32, 47, 16, REDSTONE), (47, 32, 16, REDSTONE)],
        ),
        (vec![0; 26], vec![(32, 24, 24, REDSTONE)]),
    ];
    for (fills, placements) in cases {
        check_reach_palette((2, 0, fills, placements))?;
    }
    Ok(())
}

mod exhaustive {
    use super::*;

    proptest! {
        #[test]
        fn the_reach_palette_keeps_every_type_that_reaches_the_output(parts in world_parts()) {
            check_reach_palette(parts)?;
        }
    }
}
