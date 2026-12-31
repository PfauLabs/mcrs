use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::query::{Changed, With};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::{Commands, Populated};
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_attribute_key::{AttributeModifier, ModifierOperation};
use mcrs_minecraft_engine_mob_attributes::{AttributeEdit, Attributes};
use mcrs_minecraft_engine_player_state::OwnAttributesSet;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_entity_attribute::{InstanceEdit, InstanceModifier};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_resource::rl;

const CREATIVE_RANGES: [(Attribute, AttributeModifier<'static>); 2] = [
    (
        Attribute::BlockInteractionRange,
        AttributeModifier {
            id: rl!("minecraft:creative_mode_block_range"),
            amount: 0.5,
            operation: ModifierOperation::AddValue,
        },
    ),
    (
        Attribute::EntityInteractionRange,
        AttributeModifier {
            id: rl!("minecraft:creative_mode_entity_range"),
            amount: 2.0,
            operation: ModifierOperation::AddValue,
        },
    ),
];

#[derive(Clone, Copy, Debug, Default)]
pub struct CreativeRangePlugin;

impl Plugin for CreativeRangePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            give_creative_ranges
                .in_set(TickSet::Project)
                .before(OwnAttributesSet),
        );
    }
}

fn give_creative_ranges(
    players: Populated<(Entity, &PlayerGameMode), (With<Attributes>, Changed<PlayerGameMode>)>,
    mut commands: Commands,
) {
    for (player, mode) in &players {
        for (attribute, modifier) in &CREATIVE_RANGES {
            let edit = if mode.0 == GameMode::Creative {
                InstanceEdit::Put(InstanceModifier::transient(modifier))
            } else {
                InstanceEdit::Remove(modifier.id.to_buf())
            };
            commands.trigger(AttributeEdit::instance(player, *attribute, edit));
        }
    }
}
