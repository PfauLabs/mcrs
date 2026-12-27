use bevy_app::App;
use bevy_app::Plugin;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_ai::Anger;

use crate::WolfGoals;

#[derive(Clone, Copy)]
pub(crate) struct WildWolfPlugin;

impl Plugin for WildWolfPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MobAiPlugin::new(wild_wolf_ai, PANIC_CAUSES));
        app.add_observer(make_neutral);
    }
}

fn wild_wolf_ai(entity_type: EntityType) -> Option<WolfGoals> {
    (entity_type == EntityType::Wolf).then(WolfGoals::default)
}

fn make_neutral(add: On<Add<Mob>>, mobs: Query<&EntityType>, mut commands: Commands) {
    let entity = add.event().entity;
    if mobs.get(entity) == Ok(&EntityType::Wolf) {
        commands.entity(entity).insert_if_new(Anger::default());
    }
}
