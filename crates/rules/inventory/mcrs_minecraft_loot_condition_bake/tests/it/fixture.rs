use std::sync::LazyLock;

use mcrs_minecraft_loot_condition_bake::add_loot_conditions;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_registry_fixtures::test_registries_with;

static LOOT_REGISTRIES: LazyLock<Registries> =
    LazyLock::new(|| test_registries_with(add_loot_conditions));

pub fn loot_registries() -> &'static Registries {
    &LOOT_REGISTRIES
}
