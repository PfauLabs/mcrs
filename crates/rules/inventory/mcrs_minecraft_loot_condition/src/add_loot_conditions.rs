use mcrs_minecraft_registries::Declaration;
use mcrs_minecraft_registry_load::RegistryAdditions;

use crate::condition_file::ConditionFile;
use crate::float_provider_file::FloatProviderFile;
use crate::int_provider_file::IntProviderFile;

pub fn add_loot_conditions(additions: &mut RegistryAdditions) {
    additions.declarations.extend([
        Declaration::data::<ConditionFile>().into(),
        Declaration::data::<IntProviderFile>().into(),
        Declaration::data::<FloatProviderFile>().into(),
    ]);
}
