use mcrs_minecraft_block::definition::{BlockDefinitions, LootId};
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_loot_condition_bake::{LootRegistriesMissing, bake_named_entries};
use mcrs_minecraft_loot_table::{BakedLoot, LootTables};
use mcrs_minecraft_registries::Registries;

use crate::bake_item_rules::bake_item_rules;
use crate::baker;
use crate::issue_owner::IssueOwner;
use crate::loot_issue::{LootIssue, LootProblem};
use crate::loot_table_file::LootTableFile;

pub fn bake_loot_tables(
    definitions: &BlockDefinitions,
    registries: &Registries,
    items: &ItemTable,
) -> Result<(BakedLoot, Vec<LootIssue>), LootRegistriesMissing> {
    let mut issues = Vec::new();
    let files = LootRegistriesMissing::require::<LootTableFile>(registries)?;
    let rules = bake_item_rules(registries, items);
    let (entries, entry_issues) = bake_named_entries(definitions, registries, *items)?;
    issues.extend(entry_issues.into_iter().map(|issue| LootIssue {
        name: issue.entry,
        owner: IssueOwner::Named(issue.kind),
        path: String::new(),
        problem: LootProblem::Condition(issue.problem),
    }));
    let names = RegistryNames::new(registries, items);
    let baked = baker::bake(definitions, registries, &names, &entries, &mut issues)?;
    let tables = baked.tables.into_boxed_slice();
    let reads = baked.reads.into_boxed_slice();
    let named = files.len();
    let by_block = (0..definitions.loot_table_count())
        .map(|number| {
            let name = u16::try_from(number)
                .ok()
                .and_then(|number| definitions.loot_table(LootId(number)))?;
            let id = files.by_name(name.as_location());
            if id.is_none() {
                issues.push(LootIssue {
                    name: name.clone(),
                    owner: IssueOwner::Table,
                    path: String::new(),
                    problem: LootProblem::MissingTable,
                });
            }
            id
        })
        .collect();
    let tables = LootTables::new(tables, named, reads, by_block, rules);
    Ok((
        BakedLoot {
            tables,
            named: entries,
        },
        issues,
    ))
}
