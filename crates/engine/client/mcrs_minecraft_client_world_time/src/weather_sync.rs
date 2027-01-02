use bevy::prelude::*;
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundGameEvent;
use mcrs_minecraft_protocol_clientbound::game_event::GameEventKind;

pub(crate) fn add_systems(app: &mut App) {
    app.add_observer(on_game_event);
}

fn on_game_event(event: On<Received<ClientboundGameEvent>>, mut levels: Query<&mut WeatherLevel>) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Ok(mut weather) = levels.get_mut(event.entity) else {
        return;
    };
    let mut next = *weather;
    let (level, value) = match packet.game_event {
        GameEventKind::BeginRaining => (&mut next.rain, 1.0),
        GameEventKind::EndRaining => (&mut next.rain, 0.0),
        GameEventKind::RainLevelChange(value) => (&mut next.rain, value),
        GameEventKind::ThunderLevelChange(value) => (&mut next.thunder, value),
        _ => return,
    };
    if value.is_nan() {
        return;
    }
    *level = value.clamp(0.0, 1.0);
    weather.set_if_neq(next);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_client_session_fixtures::receive;

    fn test_app() -> (App, Entity) {
        let mut app = App::new();
        add_systems(&mut app);
        let connection = app.world_mut().spawn(WeatherLevel::default()).id();
        (app, connection)
    }

    fn level(app: &App, connection: Entity) -> WeatherLevel {
        *app.world().get::<WeatherLevel>(connection).unwrap()
    }

    fn game_event(app: &mut App, connection: Entity, game_event: GameEventKind) {
        receive(app, connection, &ClientboundGameEvent { game_event }).unwrap();
    }

    #[test]
    fn weather_game_events_update_immediately_without_stepping() {
        let (mut app, connection) = test_app();
        game_event(&mut app, connection, GameEventKind::RainLevelChange(0.6));
        game_event(&mut app, connection, GameEventKind::ThunderLevelChange(0.8));
        assert_eq!(
            level(&app, connection),
            WeatherLevel {
                rain: 0.6,
                thunder: 0.8,
            }
        );

        game_event(&mut app, connection, GameEventKind::BeginRaining);
        assert_eq!(
            level(&app, connection),
            WeatherLevel {
                rain: 1.0,
                thunder: 0.8,
            }
        );
        game_event(&mut app, connection, GameEventKind::EndRaining);
        assert_eq!(
            level(&app, connection),
            WeatherLevel {
                rain: 0.0,
                thunder: 0.8,
            }
        );
    }

    #[test]
    fn weather_levels_clamp_to_the_unit_range_and_ignore_nan() {
        let (mut app, connection) = test_app();
        for (input, rain) in [
            (1.8, 1.0),
            (-0.5, 0.0),
            (f32::INFINITY, 1.0),
            (f32::NEG_INFINITY, 0.0),
            (0.4, 0.4),
            (f32::NAN, 0.4),
        ] {
            game_event(&mut app, connection, GameEventKind::RainLevelChange(input));
            game_event(
                &mut app,
                connection,
                GameEventKind::ThunderLevelChange(input),
            );
            assert_eq!(
                level(&app, connection),
                WeatherLevel {
                    rain,
                    thunder: rain,
                },
                "{input}"
            );
        }
    }
}
