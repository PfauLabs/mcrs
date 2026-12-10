use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_command::{LootCheck, LootDefinition, LootFault, LootKind};
use mcrs_minecraft_loot_condition::{ConditionFile, LootRegistriesMissing};
use mcrs_minecraft_loot_table::{LootRejection, LootTableFile, LootTables, ModifierFile};
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::from_tag;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocation;
use serde::de::DeserializeOwned;

pub(crate) struct LootChecker<'a> {
    pub(crate) loot: &'a LootTables,
    pub(crate) definitions: &'a BlockDefinitions,
    pub(crate) registries: &'a Registries,
}

const NOT_FOUND: LootFault = LootFault::Unresolved("the element does not exist");
const NOT_DECODED: LootFault = LootFault::Unresolved("the definition does not decode");

impl LootChecker<'_> {
    pub(crate) fn check(
        &self,
        check: LootCheck,
        definition: LootDefinition<'_>,
    ) -> Result<(), LootFault> {
        match definition {
            LootDefinition::Named(name) => self.named(check, name),
            LootDefinition::Inline(tag) => self.inline(check, tag),
        }
    }

    fn named(&self, check: LootCheck, name: ResourceLocation<'_>) -> Result<(), LootFault> {
        let rejected = match check.kind {
            LootKind::Predicate => {
                let id = LootRegistriesMissing::require::<ConditionFile>(self.registries)
                    .map_err(|_| NOT_FOUND)?
                    .by_name(name)
                    .ok_or(NOT_FOUND)?;
                self.loot.check_named_predicate(id, check.key_set)
            }
            LootKind::Table => {
                let id = LootRegistriesMissing::require::<LootTableFile>(self.registries)
                    .map_err(|_| NOT_FOUND)?
                    .by_name(name)
                    .ok_or(NOT_FOUND)?;
                self.loot.check_named_table(id, check.key_set)
            }
            LootKind::Modifier => {
                let id = LootRegistriesMissing::require::<ModifierFile>(self.registries)
                    .map_err(|_| NOT_FOUND)?
                    .by_name(name)
                    .ok_or(NOT_FOUND)?;
                self.loot.check_named_modifier(id, check.key_set)
            }
        };
        rejected.map_err(fault)
    }

    fn inline(&self, check: LootCheck, tag: &NbtTag) -> Result<(), LootFault> {
        let rejected = match check.kind {
            LootKind::Predicate => {
                let file: ConditionFile = decode(tag)?;
                self.loot
                    .check_predicate(self.definitions, self.registries, &file, check.key_set)
            }
            LootKind::Table => {
                let file: LootTableFile = decode(tag)?;
                self.loot
                    .check_table(self.definitions, self.registries, &file, check.key_set)
            }
            LootKind::Modifier => {
                let file: ModifierFile = decode(tag)?;
                self.loot
                    .check_modifier(self.definitions, self.registries, &file, check.key_set)
            }
        };
        rejected.map_err(fault)
    }
}

fn decode<T: DeserializeOwned>(tag: &NbtTag) -> Result<T, LootFault> {
    from_tag(tag.clone()).map_err(|_| NOT_DECODED)
}

fn fault(rejection: LootRejection) -> LootFault {
    match rejection {
        LootRejection::NotAllowed { .. } => LootFault::NotAllowed,
        LootRejection::RegistriesMissing(_) => {
            LootFault::Unresolved("a loot registry is not loaded")
        }
        _ => LootFault::Unresolved("the definition refers to an element that does not exist"),
    }
}
