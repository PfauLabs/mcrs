use bevy_ecs::message::MessageReader;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_enchantment_key::enchantment_effect_component_type_keys::EnchantmentEffectComponentType;
use mcrs_minecraft_engine_damage::Died;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_player_state::PlayerShape;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_entity_key::BirthSource;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_inventory_player::ArmourSlot;
use mcrs_minecraft_inventory_player::MAIN;
use mcrs_minecraft_inventory_player::OFF_HAND;
use mcrs_minecraft_item_entity::Cause;
use mcrs_minecraft_item_entity::HandVelocity;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_player_holders::EnchantmentEffects;
use mcrs_minecraft_vanilla_item_launch::Form;
use mcrs_minecraft_vanilla_item_launch::ItemEntityCommandsExt;
use mcrs_minecraft_vanilla_item_launch::Launch;

pub(crate) fn drop_inventory(
    mut deaths: MessageReader<Died>,
    rules: Option<Res<GameRules>>,
    effects: Res<EnchantmentEffects>,
    players: Query<
        (
            &Slots,
            PlayerShape,
            Option<&EntityUuid>,
            Option<&PlayerGameMode>,
        ),
        With<Player>,
    >,
    stacks: Stacks,
    mut commands: Commands,
) {
    let keep = rules.is_some_and(|rules| rules.is_on(GameRule::KeepInventory));
    if keep {
        deaths.clear();
        return;
    }
    for death in deaths.read() {
        let Ok((slots, shape, uuid, game_mode)) = players.get(death.target) else {
            continue;
        };
        if game_mode.is_some_and(|mode| mode.0 == GameMode::Spectator) {
            continue;
        }
        let launch = Launch {
            source: BirthSource::Entity(uuid.copied().unwrap_or_default()),
            form: Form::Hand {
                feet: death.position,
                eye_height: shape.dimensions().eye_height,
                velocity: HandVelocity::Scatter,
            },
            values: ItemEntity::with_pickup_delay(Cause::PlayerDeath.pickup_delay()),
        };
        let equipment = ArmourSlot::ALL.map(ArmourSlot::index);
        let order = MAIN.chain([OFF_HAND]).chain(equipment);
        for stack in order.filter_map(|index| slots.get(usize::from(index))) {
            let view = stacks.view(stack);
            let held: Option<Enchantments<'_>> = view.as_ref().and_then(Holds::get);
            let vanishes = held.is_some_and(|enchantments| {
                effects.any_has(
                    &enchantments,
                    EnchantmentEffectComponentType::PreventEquipmentDrop,
                )
            });
            if vanishes {
                commands.entity(stack).despawn();
            } else {
                commands.entity(stack).launch(launch);
            }
        }
    }
}
