use bevy_app::{App, Plugin};
use bevy_ecs::lifecycle::Insert;
use bevy_ecs::observer::On;
use bevy_ecs::system::{Commands, Query};
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_mob_attributes::AttributeEdit;
use mcrs_minecraft_entity::SPRINT_MODIFIER;
use mcrs_minecraft_entity_attribute::{InstanceEdit, InstanceModifier};
use mcrs_minecraft_entity_value::PlayerSprinting;

#[derive(Clone, Copy, Debug, Default)]
pub struct SprintAttributePlugin;

impl Plugin for SprintAttributePlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(give_sprint_modifier);
    }
}

fn give_sprint_modifier(
    insert: On<Insert<PlayerSprinting>>,
    players: Query<&PlayerSprinting>,
    mut commands: Commands,
) {
    let player = insert.event().entity;
    let Ok(sprinting) = players.get(player) else {
        return;
    };
    let edit = if sprinting.0 {
        InstanceEdit::Put(InstanceModifier::transient(&SPRINT_MODIFIER))
    } else {
        InstanceEdit::Remove(SPRINT_MODIFIER.id.to_buf())
    };
    commands.trigger(AttributeEdit::instance(
        player,
        Attribute::MovementSpeed,
        edit,
    ));
}
