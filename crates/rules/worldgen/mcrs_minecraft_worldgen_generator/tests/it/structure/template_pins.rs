use crate::fault::Checked;

use super::template_parity::block_entity_types;
use super::template_parity::feature_program;
use super::template_parity::region;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, FeatureBuffers, Site};
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::corpus_features;
use mcrs_voxel::BlockPos;

mod exhaustive {
    use super::*;

    #[test]
    fn a_fossil_with_too_many_empty_corners_places_nothing() -> Checked {
        let node = &corpus_features().features[&rl!("minecraft:fossil_coal").to_buf()];
        let program = feature_program(node)?;
        let generator = program.generator_at(0, 0).expect("a fossil compiles");
        let mut region = region(BlockPos::new(-16, 60, -16), BlockPos::new(31, 99, 31), 0)?;
        let world = region.world.clone();
        let mut buffers = FeatureBuffers::default();
        let mut run = program.run(&mut buffers.nested, &mut buffers.ore, &mut buffers.tree);
        let mut rng = WorldgenRandom::new(7);
        let mut denied = DeniedAccesses::default();
        let placed = generator.place(
            &mut run,
            &mut Site {
                volume: &mut region,
                states: &world,
                denied: &mut denied,
                rng: &mut rng,
            },
            BlockPos::new(8, 64, 8),
            &|_| true,
        );
        assert!(!placed);
        assert!(region.writes.is_empty());
        let mut expected = WorldgenRandom::new(7);
        for bound in [4, 8, 10] {
            expected.next_i32_bound(bound);
        }
        assert_eq!(rng.next_i64(), expected.next_i64());
        Ok(())
    }

    #[test]
    fn suspicious_sand_and_gravel_hold_a_brushable_block_entity() -> Checked {
        let type_of = block_entity_types()?;
        for sand in ["minecraft:suspicious_sand", "minecraft:suspicious_gravel"] {
            assert_eq!(type_of[sand], "minecraft:brushable_block");
        }
        Ok(())
    }
}
