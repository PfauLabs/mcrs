use bevy_ecs::query::With;
use bevy_ecs::system::{Query, Res, SystemParam};
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_engine_bus::{
    GameTime, OutboundPlayerPacket, PacketPayload, set_time_payload, to,
};
use mcrs_minecraft_engine_dimension::{Dimension, HasWeather};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::{Weather, ticking_state, ticking_step, weather_packets};
use mcrs_minecraft_engine_tick::TickState;
use mcrs_minecraft_environment::{AdvanceTime, WorldClocks};

use crate::respawn_packet::level_load_start;

#[derive(Clone, Debug)]
pub struct LevelInfo {
    time: PacketPayload,
    weather: Option<WeatherLevel>,
    tick_state: Option<TickState>,
}

impl LevelInfo {
    fn new(
        time: PacketPayload,
        weather: Option<WeatherLevel>,
        tick_state: Option<TickState>,
    ) -> Self {
        Self {
            time,
            weather,
            tick_state,
        }
    }
}

pub fn level_info_packets(
    session: PlayerSession,
    level: LevelInfo,
    mut push: impl FnMut(OutboundPlayerPacket),
) {
    push(to(session, level.time));
    if let Some(weather) = level.weather {
        for packet in weather_packets(None, weather) {
            push(to(session, packet));
        }
    }
    push(to(session, level_load_start()));
    if let Some(state) = level.tick_state {
        push(to(session, ticking_state(state)));
        push(to(session, ticking_step(state.steps())));
    }
}

#[derive(SystemParam)]
pub struct LevelState<'w, 's> {
    game_time: Res<'w, GameTime>,
    clocks: Option<Res<'w, WorldClocks>>,
    advance_time: Option<Res<'w, AdvanceTime>>,
    weather: Option<Res<'w, Weather>>,
    tick_state: Option<Res<'w, TickState>>,
    weather_dimensions: Query<'w, 's, (), (With<Dimension>, With<HasWeather>)>,
}

impl LevelState<'_, '_> {
    #[must_use]
    pub fn game_time(&self) -> GameTime {
        *self.game_time
    }

    #[must_use]
    pub fn level_info(&self) -> LevelInfo {
        LevelInfo::new(
            set_time_payload(
                *self.game_time,
                self.clocks.as_deref().unwrap_or(&WorldClocks::default()),
                self.advance_time.as_deref().is_none_or(|advance| advance.0),
            ),
            self.weather
                .as_deref()
                .filter(|_| !self.weather_dimensions.is_empty())
                .map(|weather| weather.level),
            self.tick_state.as_deref().copied(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use alloc::vec::Vec;
    use mcrs_minecraft_protocol_clientbound::GameEventKind;
    use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundGameEvent;

    #[test]
    fn the_level_packets_carry_the_rain_case_of_the_strengths() {
        use GameEventKind::{
            BeginRaining, LevelChunksLoadStart, RainLevelChange, ThunderLevelChange,
        };
        let below = f32::from_bits(0.2f32.to_bits() - 1);
        let level = |rain, thunder| Some(WeatherLevel { rain, thunder });
        let cases = [
            (None, vec![LevelChunksLoadStart]),
            (level(0.0, 0.0), vec![LevelChunksLoadStart]),
            (level(below, 1.0), vec![LevelChunksLoadStart]),
            (
                level(0.2, 0.0),
                vec![
                    BeginRaining,
                    RainLevelChange(0.2),
                    ThunderLevelChange(0.0),
                    LevelChunksLoadStart,
                ],
            ),
            (
                level(0.55, 0.3),
                vec![
                    BeginRaining,
                    RainLevelChange(0.55),
                    ThunderLevelChange(0.3),
                    LevelChunksLoadStart,
                ],
            ),
            (
                level(1.0, 1.0),
                vec![
                    BeginRaining,
                    RainLevelChange(1.0),
                    ThunderLevelChange(1.0),
                    LevelChunksLoadStart,
                ],
            ),
        ];
        for (weather, expected) in cases {
            let time = set_time_payload(GameTime(0), &WorldClocks::default(), true);
            let mut events = Vec::new();
            level_info_packets(
                PlayerSession(1),
                LevelInfo::new(time, weather, None),
                |packet| {
                    if let PacketPayload::GameEvent(ClientboundGameEvent { game_event }) =
                        packet.data
                    {
                        events.push(game_event);
                    }
                },
            );
            assert_eq!(events, expected, "{weather:?}");
        }
    }
}
