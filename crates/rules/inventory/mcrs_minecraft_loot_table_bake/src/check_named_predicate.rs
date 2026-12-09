use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot::registry_keys::LootCondition;
use mcrs_minecraft_loot_condition_bake::ConditionProblem;
use mcrs_minecraft_loot_table::LootTables;
use mcrs_minecraft_resource_id::Id;

use crate::loot_issue::{LootProblem, LootRejection};

pub fn check_named_predicate(
    tables: &LootTables,
    id: Id<LootCondition>,
    key_set: ContextKeySet,
) -> Result<(), LootRejection> {
    let reads = tables
        .entries()
        .predicate_reads(id)
        .ok_or_else(|| LootRejection::Unresolved {
            path: String::new(),
            problem: LootProblem::Condition(ConditionProblem::UnknownPredicate(
                id.index().to_string(),
            )),
        })?;
    LootRejection::check(reads, key_set)
}
