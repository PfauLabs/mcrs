use bevy::math::DVec3;
use mcrs_minecraft_client_player::{ClientPlayerPlugin, FoodLevel, GameModePlugin, player_at};
use mcrs_minecraft_client_session_fixtures::TestSession;
use mcrs_minecraft_damage::Vitals;

pub fn session(position: DVec3) -> TestSession {
    TestSession::new(
        (GameModePlugin, ClientPlayerPlugin),
        (
            player_at(position, 0.0, 0.0),
            Vitals::new(20.0),
            FoodLevel {
                food: 20,
                saturation: 5.0,
            },
        ),
    )
}
