use mcrs_minecraft_worldgen_generator_fixtures::support::corpus;
use mcrs_minecraft_worldgen_generator_fixtures::support::material_biomes;
use mcrs_minecraft_worldgen_generator_fixtures::support::router_blocks;
use mcrs_minecraft_worldgen_generator_fixtures::support::test_registries;

use mcrs_minecraft_worldgen_fixtures::registry;

use mcrs_minecraft_worldgen_density_function::NoiseGeneratorSettings;

use mcrs_minecraft_worldgen_density_router::RouterBuild;

#[test]
fn every_shipped_noise_settings_compiles_its_material_rules() {
    use std::collections::BTreeMap;

    use mcrs_minecraft_worldgen_surface::compile::build_router_and_material;
    use mcrs_minecraft_worldgen_surface::{
        MaterialConditionHolder, MaterialInputs, MaterialRuleHolder,
    };

    use mcrs_minecraft_worldgen_generator::block_state::try_resolve_state;

    let rules: BTreeMap<ResourceLocationBuf, MaterialRuleHolder> = registry("material_rule");
    let conditions: BTreeMap<ResourceLocationBuf, MaterialConditionHolder> =
        registry("material_condition");
    let biomes = material_biomes(test_registries());
    let functions = registry("density_function");
    let noises = registry("noise");

    let mut seen = 0;
    for (id, settings) in registry::<NoiseGeneratorSettings>("noise_settings") {
        let name = id.path();
        let inputs = MaterialInputs {
            rules: &rules,
            conditions: &conditions,
            block: &|state| try_resolve_state(corpus(), state).map(|state| state.number().into()),
            biomes: &biomes,
        };
        build_router_and_material(
            &settings,
            &functions,
            &noises,
            42,
            RouterBuild::default(),
            router_blocks(corpus()),
            &inputs,
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"));
        seen += 1;
    }
    assert!(seen >= 8, "only {seen} noise settings were checked");
}

use mcrs_minecraft_resource::ResourceLocationBuf;
