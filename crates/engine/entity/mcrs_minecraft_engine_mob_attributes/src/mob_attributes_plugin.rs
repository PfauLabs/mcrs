use crate::apply_attribute_edit::apply_attribute_edit;
use crate::attribute_changed::AttributeChanged;
use crate::attributes::Attributes;
use bevy_app::App;
use bevy_app::Plugin;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use mcrs_minecraft_attribute_key::AttributeBases;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_entity::attribute_bases;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

#[derive(Clone, Copy, Debug, Default)]
pub struct MobAttributesPlugin;

impl Plugin for MobAttributesPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) =
            app.try_register_required_components_with::<Player, Attributes>(player_attributes)
        {
            tracing::error!("a player does not require its attributes: {error}");
        }
        if !app.is_plugin_added::<AttributeEditPlugin>() {
            app.add_plugins(AttributeEditPlugin);
        }
        app.add_observer(give_type_attributes);
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AttributeEditPlugin;

impl Plugin for AttributeEditPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<AttributeChanged>();
        app.add_observer(apply_attribute_edit);
    }
}

fn give_type_attributes(
    add: On<Add<Mob>>,
    mobs: Query<&EntityType, With<Mob>>,
    mut commands: Commands,
) {
    let entity = add.event().entity;
    let Some(bases) = mobs.get(entity).ok().copied().and_then(attribute_bases) else {
        return;
    };
    commands
        .entity(entity)
        .try_insert_if_new(Attributes::new(AttributeInstances::new(bases)));
}

fn player_attributes() -> Attributes {
    Attributes::new(AttributeInstances::new(PLAYER_BASES))
}

pub(crate) const PLAYER_BASES: AttributeBases = match attribute_bases(EntityType::Player) {
    Some(bases) => bases,
    None => AttributeBases::new(&[], &[]),
};

const _: () = assert!(
    attribute_bases(EntityType::Player).is_some(),
    "a player is a living entity and has bases"
);
