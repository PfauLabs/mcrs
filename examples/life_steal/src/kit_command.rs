use bevy_ecs::system::{Commands, Res};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult, CommandTargets};
use mcrs_minecraft_command_effects::{Call, CommandOutput, Feedback};
use mcrs_minecraft_enchantment::{EnchantmentLevel, Enchantments};
use mcrs_minecraft_engine_item::{ItemCommandsExt, StackCommandsExt};
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack::{Count, ItemStack, Kind};
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_text::IntoText;

use crate::life_steal_plugin::{LIFE_STEAL, THORNS, enchantment_id};

const LEVEL: u8 = 3;

/// Gives the player a sword with Life Steal and a chestplate with Thorns.
pub(crate) fn give_kit(
    call: Call<()>,
    targets: Res<CommandTargets>,
    registries: Res<CurrentRegistries>,
    table: Res<ItemTable>,
    mut commands: Commands,
    mut output: CommandOutput,
) -> CommandResult {
    let player = call
        .invocation
        .source
        .player
        .and_then(|player| targets.players.get(player)?.entity)
        .ok_or_else(|| failure("Only a player can do this"))?;
    let kit = [
        (Item::DiamondSword, LIFE_STEAL),
        (Item::DiamondChestplate, THORNS),
    ];
    for (item, enchantment) in kit {
        let stack = enchanted(&registries, *table, item, enchantment)
            .ok_or_else(|| failure("The registries do not hold the enchantments of the kit"))?;
        commands.spawn_stack(stack).put_in(player);
    }
    output.success(
        call.invocation,
        "Hit something with the sword".into_text(),
        Feedback::SourceAndOperators,
    );
    Ok(1)
}

fn enchanted(
    registries: &CurrentRegistries,
    table: ItemTable,
    item: Item,
    enchantment: ResourceLocation<'static>,
) -> Option<ItemStack> {
    let levels = [EnchantmentLevel {
        enchantment: enchantment_id(registries, enchantment)?,
        level: LEVEL.try_into().ok()?,
    }];
    ItemStack::new(Kind(item.id().number()), Count::ONE)
        .set_typed(Enchantments::new(&levels)?, &table, &table)
        .ok()
}

fn failure(text: &str) -> CommandFailure {
    CommandFailure(text.to_owned().into_text())
}
