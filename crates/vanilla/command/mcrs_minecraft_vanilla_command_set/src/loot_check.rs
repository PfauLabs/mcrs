use bevy_ecs::entity::Entity;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_command::{LootCheck, LootDefinition, LootFault, LootKind};
use mcrs_minecraft_command_argument_vanilla::LootValue;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot_condition::{LootContext, LootWorld};
use mcrs_minecraft_loot_condition_bake::LootRegistriesMissing;
use mcrs_minecraft_loot_condition_file::ConditionFile;
use mcrs_minecraft_loot_table::{BakedLoot, PredicateRef};
use mcrs_minecraft_loot_table_bake::{LootProbe, LootRejection, LootTableFile, ModifierFile};
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::from_tag;
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocation;
use serde::de::DeserializeOwned;

pub struct LootChecker<'a> {
    pub(crate) loot: &'a BakedLoot,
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
        let names = LootProbe::item_names(&self.loot.named, self.registries);
        let probe = LootProbe::new(
            &self.loot.tables,
            &self.loot.named,
            self.definitions,
            self.registries,
            &names,
        );
        match definition {
            LootDefinition::Named(name) => self.named(&probe, check, name),
            LootDefinition::Inline(tag) => self.inline(&probe, check, tag),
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
                self.loot.tables.test_predicate(
                    &self.loot.named,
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
                let names = LootProbe::item_names(&self.loot.named, self.registries);
                let baked = LootProbe::new(
                    &self.loot.tables,
                    &self.loot.named,
                    self.definitions,
                    self.registries,
                    &names,
                )
                .bake_predicate(&file, ContextKeySet::CommandPredicate)
                .map_err(fault)?;
                self.loot.tables.test_predicate(
                    &self.loot.named,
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

    fn named(
        &self,
        probe: &LootProbe<'_>,
        check: LootCheck,
        name: ResourceLocation<'_>,
    ) -> Result<(), LootFault> {
        let rejected = match check.kind {
            LootKind::Predicate => {
                let id = LootRegistriesMissing::require::<ConditionFile>(self.registries)
                    .map_err(|_| NOT_FOUND)?
                    .by_name(name)
                    .ok_or(NOT_FOUND)?;
                probe.named_predicate(id, check.key_set)
            }
            LootKind::Table => {
                let id = LootRegistriesMissing::require::<LootTableFile>(self.registries)
                    .map_err(|_| NOT_FOUND)?
                    .by_name(name)
                    .ok_or(NOT_FOUND)?;
                probe.named_table(id, check.key_set)
            }
            LootKind::Modifier => {
                let id = LootRegistriesMissing::require::<ModifierFile>(self.registries)
                    .map_err(|_| NOT_FOUND)?
                    .by_name(name)
                    .ok_or(NOT_FOUND)?;
                probe.named_modifier(id, check.key_set)
            }
        };
        rejected.map_err(fault)
    }

    fn inline(
        &self,
        probe: &LootProbe<'_>,
        check: LootCheck,
        tag: &NbtTag,
    ) -> Result<(), LootFault> {
        let rejected = match check.kind {
            LootKind::Predicate => {
                let file: ConditionFile = decode(tag)?;
                probe.predicate(&file, check.key_set)
            }
            LootKind::Table => {
                let file: LootTableFile = decode(tag)?;
                probe.table(&file, check.key_set)
            }
            LootKind::Modifier => {
                let file: ModifierFile = decode(tag)?;
                probe.modifier(&file, check.key_set)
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
