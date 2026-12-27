use super::super::fault::{Checked, OrFault};
use super::structures::frozen;
use super::template_parity::region;
use glam::IVec3;
use mcrs_minecraft_core::{Mirror, Rotation};
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_structure_piece::piece::LiquidSettings;
use mcrs_minecraft_volume::VoxelStore;
use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, Site, mask_of};
use mcrs_minecraft_worldgen_feature::template::FinalState;
use mcrs_minecraft_worldgen_generator_fixtures::structures::{
    corpus_registries, parse_state, resolve,
};
use mcrs_minecraft_worldgen_structure::Structure;
use mcrs_minecraft_worldgen_template_place::{
    CompiledProcessor, EntitySpawning, PieceTarget, PosedTemplate, place_positional,
};
use mcrs_voxel::{BlockPos, BoundingBox};
use std::collections::BTreeSet;

#[test]
fn no_jigsaw_block_stays_in_a_template_of_a_fixed_type() -> Checked {
    let names: BTreeSet<_> = corpus_registries()
        .structures
        .values()
        .filter(|structure| !matches!(structure, Structure::Jigsaw { .. }))
        .flat_map(|structure| structure.templates().iter().map(|name| name.to_buf()))
        .collect();
    let jigsaw = resolve(&parse_state("minecraft:jigsaw"));
    let mut stayed = BTreeSet::new();
    let air = mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::world_states().air;
    let drop_all = vec![CompiledProcessor::ProtectedBlocks(mask_of([air.0]))];
    for (chain, name) in [Vec::new(), drop_all]
        .iter()
        .flat_map(|chain| names.iter().map(move |name| (chain, name)))
    {
        let id = *frozen().template_ids.get(name).or_fault(name)?;
        let template = frozen().templates.get(id.0 as usize).or_fault(name)?;
        let manifest = frozen().manifest(id).or_fault(name)?;
        let min = BlockPos::new(-64, 0, -64);
        let max = BlockPos::new(63, 127, 63);
        let mut region = region(min, max, 0)?;
        let world = region.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut rng = WorldgenRandom::new(0);
        let mut spawns = Vec::new();
        let clip = BoundingBox::from_corners(min, max);
        let placed = place_positional(
            PosedTemplate {
                template,
                jigsaws: &manifest.jigsaws,
                position: IVec3::new(0, 64, 0),
                rotation: Rotation::Clockwise90,
                mirror: Mirror::None,
                pivot: IVec3::ZERO,
            },
            chain,
            LiquidSettings::ApplyWaterlogging,
            EntitySpawning::Skip,
            &mut PieceTarget {
                site: Site {
                    volume: &mut region,
                    states: &world,
                    denied: &mut denied,
                    rng: &mut rng,
                },
                spawns: &mut spawns,
                clip,
                reference: IVec3::ZERO,
            },
        );
        let palette = placed.or_fault(format!("{name} is not placed"))?;
        let block = |state: usize| world.block_of_state.get(state);
        if region
            .writes
            .iter()
            .any(|&(pos, _)| block(region.voxel(pos).number() as usize) == block(jigsaw.0 as usize))
        {
            stayed.insert(name.to_string());
        }
        if !chain.is_empty() {
            let final_states: Vec<_> = manifest
                .jigsaws
                .get(palette)
                .into_iter()
                .flatten()
                .map(|jigsaw| match jigsaw.final_state {
                    FinalState::State(state) => state,
                    FinalState::StructureVoid => world.structure_void,
                    FinalState::NoState => world.air,
                })
                .collect();
            let written: Vec<_> = region.writes.iter().map(|&(_, state)| state).collect();
            assert_eq!(written, final_states, "{name}");
        }
    }
    assert_eq!(stayed, BTreeSet::new());
    Ok(())
}
