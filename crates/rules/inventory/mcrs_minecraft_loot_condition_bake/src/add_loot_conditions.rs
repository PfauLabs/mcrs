use mcrs_minecraft_registries::Declaration;
use mcrs_minecraft_registry_load::RegistryAdditions;

use mcrs_minecraft_loot_condition_file::{ConditionFile, FloatProviderFile, IntProviderFile};

pub fn add_loot_conditions(additions: &mut RegistryAdditions) {
    additions.declarations.extend([
        Declaration::data::<ConditionFile>().into(),
        Declaration::data::<IntProviderFile>().into(),
        Declaration::data::<FloatProviderFile>().into(),
    ]);
}
