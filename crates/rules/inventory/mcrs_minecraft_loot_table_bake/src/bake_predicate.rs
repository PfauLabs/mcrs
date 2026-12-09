use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot_condition::Condition;
use mcrs_minecraft_loot_condition_bake::{ConditionBaker, ConditionFile, Reported};
use mcrs_minecraft_loot_table::LootTables;
use mcrs_minecraft_registries::Registries;

use crate::loot_issue::{LootProblem, LootRejection};

pub fn bake_predicate(
    tables: &LootTables,
    definitions: &BlockDefinitions,
    registries: &Registries,
    names: &RegistryNames<'_>,
    file: &ConditionFile,
    key_set: ContextKeySet,
) -> Result<Condition, LootRejection> {
    let mut baker = ConditionBaker::new(definitions, registries, names, tables.entries())
        .map_err(LootRejection::RegistriesMissing)?;
    let Reported { value, report } = baker.condition(file);
    if let Some(problem) = report.problems.into_iter().next() {
        return Err(LootRejection::Unresolved {
            path: String::new(),
            problem: LootProblem::Condition(problem),
        });
    }
    LootRejection::check(value.reads(), key_set)?;
    Ok(value)
}
