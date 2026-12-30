use crate::loot_roll::{LootRoll, LootStream};
use crate::loot_view::{LootFacts, LootView};
use alloc::vec::Vec;
use bevy_ecs::entity::Entity;
use bevy_ecs::system::{Local, Res, SystemParam};
use glam::DVec3;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_loot_condition::LootInputs;
use mcrs_minecraft_loot_table::{BakedLoot, KeyedSeed, LootScratch, RollError};
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_random::legacy::LegacyRandom;

#[derive(SystemParam)]
pub struct LootHost<'w, 's> {
    facts: LootFacts<'w, 's>,
    loot: Res<'w, Baked<BakedLoot>>,
    seed: Res<'w, WorldSeed>,
    time: Res<'w, GameTime>,
    scratch: Local<'s, LootScratch>,
}

impl<'w, 's> LootHost<'w, 's> {
    #[must_use]
    pub fn view(&self, placed: Option<(Entity, DVec3)>) -> LootView<'_, 'w, 's> {
        LootView {
            facts: &self.facts,
            placed,
        }
    }

    pub fn roll(
        &mut self,
        roll: &LootRoll<'_>,
        stacks: &mut Vec<Option<ItemStack>>,
    ) -> Result<(), RollError> {
        let loot = &**self.loot;
        let view = LootView {
            facts: &self.facts,
            placed: roll.placed,
        };
        let scratch = &mut *self.scratch;
        let inputs = LootInputs {
            named: &loot.named,
            context: &roll.context,
            world: &view,
        };
        match roll.stream {
            LootStream::Keyed(source) => {
                let mut random = loot.tables.keyed_stream(KeyedSeed {
                    world: self.seed.0,
                    table: roll.table,
                    tick: self.time.0.cast_unsigned(),
                    source,
                })?;
                loot.tables
                    .roll(roll.table, inputs, &mut random, scratch, stacks)
            }
            LootStream::Seeded(seed) => {
                let mut random = LegacyRandom::new(seed.get().cast_unsigned());
                loot.tables
                    .roll(roll.table, inputs, &mut random, scratch, stacks)
            }
        }
    }
}
