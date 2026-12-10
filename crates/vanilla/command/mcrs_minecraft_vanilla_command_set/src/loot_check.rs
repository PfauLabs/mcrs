use bevy_ecs::entity::Entity;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_command::{LootCheck, LootDefinition, LootFault, LootKind};
use mcrs_minecraft_command_argument_vanilla::LootValue;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot_condition::{LootContext, LootWorld};
use mcrs_minecraft_loot_condition_bake::{ConditionFile, LootRegistriesMissing};
use mcrs_minecraft_loot_table::{LootTables, PredicateRef};
use mcrs_minecraft_loot_table_bake::{
    LootRejection, LootTableFile, ModifierFile, bake_predicate, check_item_modifier,
    check_loot_table, check_named_modifier, check_named_predicate, check_named_table,
    check_predicate,
};
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::from_tag;
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocation;
use serde::de::DeserializeOwned;

pub struct LootChecker<'a> {
    pub(crate) loot: &'a LootTables,
    pub(crate) definitions: &'a BlockDefinitions,
    pub(crate) registries: &'a Registries,
}

const NOT_FOUND: LootFault = LootFault::Unresolved("the element does not exist");
const NOT_DECODED: LootFault = LootFault::Unresolved("the definition does not decode");

impl LootChecker<'_> {
    fn names(&self) -> RegistryNames<'_> {
        RegistryNames::new(self.registries, &self.loot.entries().items)
    }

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

    pub fn test_predicate<W: LootWorld<Entity>, R: Random>(
        &self,
        value: LootValue<'_>,
        context: &LootContext<'_, Entity>,
        world: &W,
        random: &mut R,
    ) -> Result<bool, LootFault> {
        let mut scratch = PredicateScratch::default();
        let tested = match value {
            LootValue::Named(name) => {
                let id = LootRegistriesMissing::require::<ConditionFile>(self.registries)
                    .map_err(|_| NOT_FOUND)?
                    .by_name(name)
                    .ok_or(NOT_FOUND)?;
                self.loot.test_predicate(
                    PredicateRef::Named(id),
                    context,
                    world,
                    random,
                    &mut scratch,
                )
            }
            LootValue::Inline(text) => {
                let tag = text.read().map_err(|_| NOT_DECODED)?;
                let file: ConditionFile = decode(&tag)?;
                let baked = bake_predicate(
                    self.loot,
                    self.definitions,
                    self.registries,
                    &self.names(),
                    &file,
                    ContextKeySet::CommandPredicate,
                )
                .map_err(fault)?;
                self.loot.test_predicate(
                    PredicateRef::Baked(&baked),
                    context,
                    world,
                    random,
                    &mut scratch,
                )
            }
        };
        tested.ok_or(NOT_FOUND)
    }

    fn named(&self, check: LootCheck, name: ResourceLocation<'_>) -> Result<(), LootFault> {
        let rejected = match check.kind {
            LootKind::Predicate => {
                let id = LootRegistriesMissing::require::<ConditionFile>(self.registries)
                    .map_err(|_| NOT_FOUND)?
                    .by_name(name)
                    .ok_or(NOT_FOUND)?;
                check_named_predicate(self.loot, id, check.key_set)
            }
            LootKind::Table => {
                let id = LootRegistriesMissing::require::<LootTableFile>(self.registries)
                    .map_err(|_| NOT_FOUND)?
                    .by_name(name)
                    .ok_or(NOT_FOUND)?;
                check_named_table(self.loot, id, check.key_set)
            }
            LootKind::Modifier => {
                let id = LootRegistriesMissing::require::<ModifierFile>(self.registries)
                    .map_err(|_| NOT_FOUND)?
                    .by_name(name)
                    .ok_or(NOT_FOUND)?;
                check_named_modifier(self.loot, id, check.key_set)
            }
        };
        rejected.map_err(fault)
    }

    fn inline(&self, check: LootCheck, tag: &NbtTag) -> Result<(), LootFault> {
        let rejected = match check.kind {
            LootKind::Predicate => {
                let file: ConditionFile = decode(tag)?;
                check_predicate(
                    self.loot,
                    self.definitions,
                    self.registries,
                    &self.names(),
                    &file,
                    check.key_set,
                )
            }
            LootKind::Table => {
                let file: LootTableFile = decode(tag)?;
                check_loot_table(
                    self.loot,
                    self.definitions,
                    self.registries,
                    &self.names(),
                    &file,
                    check.key_set,
                )
            }
            LootKind::Modifier => {
                let file: ModifierFile = decode(tag)?;
                check_item_modifier(
                    self.loot,
                    self.definitions,
                    self.registries,
                    &self.names(),
                    &file,
                    check.key_set,
                )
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
