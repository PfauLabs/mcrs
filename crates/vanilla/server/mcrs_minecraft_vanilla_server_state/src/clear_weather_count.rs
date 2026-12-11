use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_shared::Weather;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;

pub(crate) fn clear_weather_counting(weather: Res<Weather>) -> bool {
    weather.clear_ticks > 0
}

pub(crate) fn advance_weather(rules: Res<GameRules>, mut weather: ResMut<Weather>) {
    if rules.is_on(GameRule::AdvanceWeather) && weather.clear_ticks > 0 {
        weather.clear_ticks -= 1;
    }
}
