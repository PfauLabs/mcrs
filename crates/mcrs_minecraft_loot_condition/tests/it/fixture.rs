use std::sync::LazyLock;

use mcrs_minecraft_game_registries::registry_load::test_registries_with;
use mcrs_minecraft_loot_condition::add_loot_conditions;
use mcrs_minecraft_registries::Registries;

static LOOT_REGISTRIES: LazyLock<Registries> =
    LazyLock::new(|| test_registries_with(add_loot_conditions));

pub fn loot_registries() -> &'static Registries {
    &LOOT_REGISTRIES
}
