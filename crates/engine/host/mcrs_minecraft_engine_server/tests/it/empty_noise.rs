use mcrs_minecraft_engine_dimensions::{GeneratorType, GeneratorTypes};
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_world_preset::GeneratorSpawn;

pub fn empty_noise() -> GeneratorTypes {
    let mut types = GeneratorTypes::default();
    types.add(GeneratorType {
        id: rl!("minecraft:noise"),
        read: |generator| Ok(generator.clone()),
        plan: |_, _, _| Ok(()),
        spawn: |_, _| GeneratorSpawn::default(),
        sea_level: |_, _| 63,
        attach: |_, _, _| {},
    });
    types
}
