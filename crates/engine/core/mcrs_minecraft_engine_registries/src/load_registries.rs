use std::mem;

use mcrs_minecraft_datapack::PackSource;
use mcrs_minecraft_game_registries::registries::declarations;
use mcrs_minecraft_game_registries::registries::{DATAPACK_REPORT, REGISTRY_REPORT, Reports};
use mcrs_minecraft_registries::RegistriesBuilder;
use mcrs_minecraft_registry_load::{Loaded, RegistryAdditions, RegistryLoadError, load_packs};

pub fn load_registries(
    source: &dyn PackSource,
    mut additions: RegistryAdditions,
) -> Result<Loaded, RegistryLoadError> {
    let reports = Reports {
        datapack: &source.read(DATAPACK_REPORT)?,
        registries: &source.read(REGISTRY_REPORT)?,
    };
    let extra = mem::take(&mut additions.declarations);
    let declarations = declarations(reports, extra)
        .map_err(|error| RegistryLoadError::Declarations(error.to_string()))?;
    let builder = RegistriesBuilder::new(declarations).map_err(RegistryLoadError::Load)?;
    load_packs(source, builder, additions)
}
