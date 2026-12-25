use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, Local, Query, Res, ResMut};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_enchantment_effects::{EffectInputs, EnchantmentEffects, item_damage};
use mcrs_minecraft_engine_block_update::BlockBroken;
use mcrs_minecraft_engine_item::{StackCommandsExt, Stacks};
use mcrs_minecraft_engine_player::PlayerSignal;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_key::{EntityUuid, KeyedStream};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_item_equipment::{EquipmentSlot, Tool};
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_stack::{Damage, Durability};
use mcrs_minecraft_location_predicate::BlockHost;
use mcrs_minecraft_loot_table::BakedLoot;
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::xoroshiro::XoroshiroRandom;
use mcrs_minecraft_replication::MobSignal;

const WEAR_DRAW: u64 = 1 << 32;

#[derive(Resource, Default)]
pub(crate) struct PendingWear(Vec<WearRequest>);

struct WearRequest {
    stack: Entity,
    wearer: Entity,
    slot: EquipmentSlot,
    amount: i32,
}

impl PendingWear {
    pub(crate) fn push(&mut self, stack: Entity, wearer: Entity, slot: EquipmentSlot, amount: i32) {
        self.0.push(WearRequest {
            stack,
            wearer,
            slot,
            amount,
        });
    }
}

pub(crate) struct Worn {
    stack: Entity,
    durability: Durability,
    breaks: u8,
}

pub(crate) fn wear_tools(
    mut broken: MessageReader<BlockBroken>,
    stacks: Stacks,
    blocks: Option<Res<Blocks>>,
    mut pending: ResMut<PendingWear>,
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
        let Some(tool): Option<Tool> = stacks.view(stack).and_then(|view| view.get()) else {
            continue;
        };
        pending.push(
            stack,
            harvest.breaker,
            EquipmentSlot::MainHand,
            tool.damage_per_block(),
        );
    }
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
pub(crate) fn has_pending_wear(pending: Res<PendingWear>) -> bool {
    !pending.0.is_empty()
}

pub(crate) fn apply_wear(
    mut pending: ResMut<PendingWear>,
    mut stacks: Stacks,
    loot: Option<Res<Baked<BakedLoot>>>,
    effects: Option<Res<Baked<EnchantmentEffects>>>,
    clock: Res<BirthClock>,
    wearers: Query<(&EntityUuid, Option<&PlayerGameMode>)>,
    mut worn: Local<Vec<Worn>>,
    mut scratch: Local<PredicateScratch>,
    mut signals: MessageWriter<PlayerSignal>,
    mut commands: Commands,
) {
    for (index, request) in (0_u64..).zip(pending.0.drain(..)) {
        let stack = request.stack;
        let wearer = wearers.get(request.wearer).ok();
        if wearer.is_some_and(|(_, mode)| mode.is_some_and(|mode| mode.0 == GameMode::Creative)) {
            continue;
        }
        let Some(view) = stacks.view(stack) else {
            continue;
        };
        let Some(durability) = Durability::of(&view) else {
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
        let mut amount = request.amount;
        let held: Option<Enchantments<'_>> = view.get();
        if held.is_some_and(|held| !held.is_empty())
            && let (Some(effects), Some(loot)) = (effects.as_deref(), loot.as_deref())
            && let Some(value) = stacks.to_value(stack)
            && let Some(view) = stacks.view(stack)
            && let Some(held) = view.get()
            && let Some((wearer, _)) = wearer
        {
            let seed = KeyedStream::new(wearer, clock.0).seed(WEAR_DRAW.wrapping_add(index));
            amount = item_damage(
                &EffectInputs {
                    effects,
                    named: &loot.named,
                    world: &BlockHost::<_, ()>::new(|_| None),
                },
                &value,
                &held,
                amount,
                &mut XoroshiroRandom::new(seed),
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
                request.wearer,
                MobSignal::EquipmentBroken(request.slot),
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
