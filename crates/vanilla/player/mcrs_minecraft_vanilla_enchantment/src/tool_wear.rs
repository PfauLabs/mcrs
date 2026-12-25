use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::system::{Commands, Local, Res, ResMut};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_enchantment_effects::{EffectInputs, EnchantmentEffects, item_damage};
use mcrs_minecraft_engine_block_update::BlockBroken;
use mcrs_minecraft_engine_dimension::LevelRandom;
use mcrs_minecraft_engine_item::{StackCommandsExt, Stacks};
use mcrs_minecraft_engine_player::PlayerSignal;
use mcrs_minecraft_item_equipment::Tool;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_stack::{Damage, Durability};
use mcrs_minecraft_location_predicate::BlockHost;
use mcrs_minecraft_loot_table::BakedLoot;
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_replication::MobSignal;

pub(crate) struct Worn {
    stack: Entity,
    durability: Durability,
    breaks: u8,
}

pub(crate) fn wear_tools(
    mut broken: MessageReader<BlockBroken>,
    mut stacks: Stacks,
    blocks: Option<Res<Blocks>>,
    loot: Option<Res<Baked<BakedLoot>>>,
    effects: Option<Res<Baked<EnchantmentEffects>>>,
    mut random: Option<ResMut<LevelRandom>>,
    mut worn: Local<Vec<Worn>>,
    mut scratch: Local<PredicateScratch>,
    mut signals: MessageWriter<PlayerSignal>,
    mut commands: Commands,
) {
    let Some(blocks) = blocks else {
        broken.clear();
        return;
    };
    for harvest in broken.read() {
        if blocks.state(harvest.state).hardness == 0.0 {
            continue;
        }
        let Some(stack) = harvest.main_hand else {
            continue;
        };
        let Some(view) = stacks.view(stack) else {
            continue;
        };
        let (Some(tool), Some(durability)): (Option<Tool>, _) = (view.get(), Durability::of(&view))
        else {
            continue;
        };
        let pending = worn.iter().position(|worn| worn.stack == stack);
        let mut next = pending.and_then(|index| worn.get(index)).map_or(
            Worn {
                stack,
                durability,
                breaks: 0,
            },
            |worn| Worn { ..*worn },
        );
        if stacks
            .count(stack)
            .is_none_or(|count| next.breaks >= count.get())
        {
            continue;
        }
        let mut amount = tool.damage_per_block();
        let held: Option<Enchantments<'_>> = view.get();
        if held.is_some_and(|held| !held.is_empty())
            && let (Some(effects), Some(loot), Some(random)) =
                (effects.as_deref(), loot.as_deref(), random.as_deref_mut())
            && let Some(value) = stacks.to_value(stack)
            && let Some(view) = stacks.view(stack)
            && let Some(held) = view.get()
        {
            amount = item_damage(
                &EffectInputs {
                    effects,
                    named: &loot.named,
                    world: &BlockHost::<_, ()>::new(|_| None),
                },
                &value,
                &held,
                amount,
                &mut random.0,
                &mut scratch,
            );
        }
        if amount == 0 {
            continue;
        }
        next.durability = next.durability.damaged_by(amount);
        if next.durability.is_broken() {
            next.breaks = next.breaks.saturating_add(1);
            signals.write(PlayerSignal::new(
                harvest.breaker,
                MobSignal::MainHandBroken,
            ));
        }
        match pending.and_then(|index| worn.get_mut(index)) {
            Some(worn) => *worn = next,
            None => worn.push(next),
        }
    }
    for worn in worn.drain(..) {
        let mut stack = commands.entity(worn.stack);
        stack.set(Damage(worn.durability.damage()));
        if worn.breaks > 0 {
            stack.consume(worn.breaks);
        }
    }
}
