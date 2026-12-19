use bevy::app::Plugins;
use bevy::math::DVec3;
use mcrs_minecraft_client_local_player::local_player_plugin::LocalPlayerPlugin;
use mcrs_minecraft_client_player::{ClientPlayerPlugin, FoodLevel, GameModePlugin, player_at};
use mcrs_minecraft_client_session_fixtures::{TestSession, stone_floor};
use mcrs_minecraft_client_world::client_world_plugin::ClientWorldPlugin;
use mcrs_minecraft_engine_damage::InitialHealth;
use mcrs_minecraft_engine_damage::spawn_health;
use mcrs_minecraft_engine_mob_attributes::spawn_attributes;
use mcrs_minecraft_entity::attribute_bases;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_volume::ColumnLayout;

const FLOOR: ColumnLayout = ColumnLayout::new(0, 2).expect("a column extent");

pub fn session(position: DVec3) -> TestSession {
    session_with(position, ())
}

pub fn session_with<M>(position: DVec3, extra: impl Plugins<M>) -> TestSession {
    let mut session = TestSession::new(
        (
            GameModePlugin,
            ClientPlayerPlugin,
            LocalPlayerPlugin,
            ClientWorldPlugin,
            extra,
        ),
        (
            player_at(position, 0.0, 0.0),
            FoodLevel {
                food: 20,
                saturation: 5.0,
            },
        ),
    );
    let world = session.app.world_mut();
    spawn_health(
        world.commands().entity(session.player),
        InitialHealth::new(20.0),
    );
    if let Some(bases) = attribute_bases(EntityType::Player) {
        spawn_attributes(
            world.commands().entity(session.player),
            AttributeInstances::new(bases),
        );
    }
    world.flush();
    stone_floor(&mut session.app, FLOOR);
    session
}
