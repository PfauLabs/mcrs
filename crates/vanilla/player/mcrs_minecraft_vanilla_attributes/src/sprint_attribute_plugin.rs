use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::{Changed, With};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::Populated;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_mob_attributes::{AttributeEdit, Attributes};
use mcrs_minecraft_engine_player_state::PlayerSprinting;
use mcrs_minecraft_entity::SPRINT_MODIFIER;
use mcrs_minecraft_entity_attribute::{InstanceEdit, InstanceModifier};

use crate::attribute_sources::{AttributeSources, configure_attribute_sources};

#[derive(Clone, Copy, Debug, Default)]
pub struct SprintAttributePlugin;

impl Plugin for SprintAttributePlugin {
    fn build(&self, app: &mut App) {
        configure_attribute_sources(app);
        app.add_systems(
            FixedUpdate,
            give_sprint_modifier
                .in_set(AttributeSources)
                .ambiguous_with(AttributeSources),
        );
    }
}

fn give_sprint_modifier(
    players: Populated<(Entity, &PlayerSprinting), (With<Attributes>, Changed<PlayerSprinting>)>,
    mut edits: MessageWriter<AttributeEdit>,
) {
    for (player, sprinting) in &players {
        let edit = if sprinting.is_sprinting() {
            InstanceEdit::Put(InstanceModifier::transient(&SPRINT_MODIFIER))
        } else {
            InstanceEdit::Remove(SPRINT_MODIFIER.id.to_buf())
        };
        edits.write(AttributeEdit::instance(
            player,
            Attribute::MovementSpeed,
            edit,
        ));
    }
}
