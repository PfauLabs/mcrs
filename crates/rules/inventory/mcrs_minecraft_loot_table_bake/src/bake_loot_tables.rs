use crate::baker;
use crate::issue_owner::IssueOwner;
use crate::loot_issue::{LootIssue, LootProblem};
use crate::loot_table_file::LootTableFile;
use mcrs_minecraft_block::definition::{BlockDefinitions, LootId};
use mcrs_minecraft_enchantment_file::EnchantmentFile;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_loot_condition_bake::{LootRegistriesMissing, bake_named_entries};
use mcrs_minecraft_loot_table::{BakedLoot, EnchantmentRule, ItemRules, LootTables};
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocation;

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
    let named = files.values().len();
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

fn bake_item_rules(registries: &Registries, items: &ItemTable) -> ItemRules {
    let item_tags = registries.tags::<Item>();
    let enchantments = registries
        .registry::<EnchantmentFile>()
        .into_iter()
        .flat_map(mcrs_minecraft_registries::Registry::iter)
        .map(|(id, _, file)| {
            let mut supported: Vec<Kind> = match &item_tags {
                Some(tags) => file
                    .supported_items
                    .ids(tags)
                    .map(|item| Kind(item.number()))
                    .collect(),
                None => Vec::new(),
            };
            supported.sort_unstable();
            supported.dedup();
            EnchantmentRule {
                id,
                max_level: file.max_level.0,
                supported: supported.into_boxed_slice(),
            }
        })
        .collect();
    let kind = |name: &str| {
        let name = ResourceLocation::read(name).ok()?;
        let item = registries.entries::<Item>()?.by_name(name)?;
        Some(Kind(item.number()))
    };
    ItemRules {
        items: *items,
        enchantments,
        book: kind("minecraft:book"),
        enchanted_book: kind("minecraft:enchanted_book"),
    }
}
