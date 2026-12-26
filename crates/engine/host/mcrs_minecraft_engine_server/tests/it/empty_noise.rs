use mcrs_minecraft_engine_dimensions::{GeneratorType, GeneratorTypes};
use mcrs_minecraft_resource::rl;

pub fn empty_noise() -> GeneratorTypes {
    let mut types = GeneratorTypes::default();
    types.add(GeneratorType {
        id: rl!("minecraft:noise"),
        read: |generator| Ok(generator.clone()),
        plan: |_, _, _| Ok(()),
        attach: |_, _, _| Ok(()),
    });
    types
}
