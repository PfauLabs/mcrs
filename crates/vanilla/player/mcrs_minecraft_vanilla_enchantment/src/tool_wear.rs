use bevy_ecs::message::MessageReader;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Local, Query, Res};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_enchantment_effects::{EnchantmentEffects, damage_amount};
use mcrs_minecraft_engine_block_update::BlockBroken;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_item::{StackCommandsExt, Stacks};
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_stack::{Damage, ItemStack};
use mcrs_minecraft_item_table::{ItemTable, StackWithTable};
use mcrs_minecraft_loot_table::BakedLoot;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_random::xoroshiro::XoroshiroRandom;

pub(crate) fn wear_tools(
    mut broken: MessageReader<BlockBroken>,
    players: Query<(&Slots, &Selected), With<Player>>,
    mut stacks: Stacks,
    blocks: Option<Res<Blocks>>,
    loot: Option<Res<BakedLoot>>,
    effects: Res<EnchantmentEffects>,
    seed: Option<Res<WorldSeed>>,
    mut random: Local<Option<XoroshiroRandom>>,
    mut commands: Commands,
) {
    let (Some(blocks), Some(loot)) = (blocks, loot) else {
        broken.clear();
        return;
    };
    let random = random
        .get_or_insert_with(|| XoroshiroRandom::new(seed.as_deref().map_or(0, |seed| seed.0)));
    for harvest in broken.read() {
        let Ok((slots, selected)) = players.get(harvest.breaker) else {
            continue;
        };
        let Some(stack) = slots.get(usize::from(selected.0)) else {
            continue;
        };
        let Some(value): Option<ItemStack> = stacks.to_value(stack) else {
            continue;
        };
        let Some(view) = stacks.view(stack) else {
            continue;
        };
        let amount = block_damage(blocks.state(harvest.state).hardness, &view);
        let held: Option<Enchantments<'_>> = view.get();
        let amount = held.map_or(amount, |held| {
            damage_amount(&effects, &loot.named, &value, &held, amount, random)
        });
        if amount == 0 {
            continue;
        }
        let damage: Option<Damage> = view.get();
        if let Some(Damage(damage)) = damage {
            commands
                .entity(stack)
                .set(Damage(damage.saturating_add(amount)));
        }
    }
}

fn block_damage(_hardness: f32, _tool: &StackWithTable<'_, ItemTable>) -> i32 {
    0
}
