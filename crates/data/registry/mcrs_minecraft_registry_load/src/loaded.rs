use mcrs_minecraft_datapack::PackStack;
use mcrs_minecraft_registries::{Diagnostics, Registries};

pub struct Loaded {
    pub registries: Registries,
    pub diagnostics: Diagnostics,
    pub stack: PackStack,
}
