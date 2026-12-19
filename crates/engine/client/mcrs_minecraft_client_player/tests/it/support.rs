use bevy::math::DVec3;
use mcrs_minecraft_client_player::{ClientPlayerPlugin, FoodLevel, GameModePlugin, player_at};
use mcrs_minecraft_client_session_fixtures::TestSession;
use mcrs_minecraft_engine_damage::InitialHealth;
use mcrs_minecraft_engine_damage::spawn_health;

pub fn session(position: DVec3) -> TestSession {
    let mut session = TestSession::new(
        (GameModePlugin, ClientPlayerPlugin),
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
    world.flush();
    session
}
