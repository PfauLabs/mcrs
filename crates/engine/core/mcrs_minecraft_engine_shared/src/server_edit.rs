use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;
use mcrs_minecraft_core::{DifficultyEdit, DifficultySettings};
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_engine_tick::{PaceEdit, TickPace, TickState};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::GameEventKind;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundChangeDifficulty, ClientboundGameEvent, ClientboundTickingState,
    ClientboundTickingStep,
};

use mcrs_minecraft_engine_dimension::GameRules;

use mcrs_minecraft_engine_bus::PacketPayload;

#[derive(Event, Clone, Copy, Debug, PartialEq)]
pub enum ServerEdit {
    GameRule { rule: GameRule, value: i32 },
    ClearWeather { ticks: u32 },
    Pace(PaceEdit),
    Difficulty(DifficultyEdit),
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorldDifficulty(pub DifficultySettings);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Weather {
    pub clear_ticks: u32,
    pub rain_ticks: u32,
    pub thunder_ticks: u32,
    pub raining: bool,
    pub thundering: bool,
    pub level: WeatherLevel,
}

impl Weather {
    #[must_use]
    pub fn initial_level(&self) -> WeatherLevel {
        WeatherLevel {
            rain: strength(self.raining),
            thunder: strength(self.raining && self.thundering),
        }
    }

    #[must_use]
    pub fn target_level(&self) -> WeatherLevel {
        WeatherLevel {
            rain: strength(self.raining),
            thunder: strength(self.thundering),
        }
    }
}

fn strength(on: bool) -> f32 {
    if on { 1.0 } else { 0.0 }
}

pub fn apply_edit(mut world: DeferredWorld, edit: ServerEdit) {
    match edit {
        ServerEdit::GameRule { rule, value } => {
            if let Some(mut rules) = world.get_resource_mut::<GameRules>() {
                rules.set(rule, value);
            }
        }
        ServerEdit::ClearWeather { ticks } => {
            if let Some(mut weather) = world.get_resource_mut::<Weather>() {
                let level = weather.level;
                weather.set_if_neq(Weather {
                    clear_ticks: ticks,
                    level,
                    ..Weather::default()
                });
            }
        }
        ServerEdit::Pace(edit) => {
            if let Some(mut pace) = world.get_resource_mut::<TickPace>() {
                pace.edit(edit);
            } else if let Some(mut state) = world.get_resource_mut::<TickState>() {
                state.edit(edit);
            }
        }
        ServerEdit::Difficulty(edit) => {
            if let Some(mut current) = world.get_resource_mut::<WorldDifficulty>()
                && let Some(next) = current.0.apply(edit)
            {
                current.set_if_neq(WorldDifficulty(next));
            }
        }
    }
}

pub fn change_difficulty(settings: DifficultySettings) -> PacketPayload {
    PacketPayload::ChangeDifficulty(ClientboundChangeDifficulty {
        difficulty: settings.difficulty(),
        locked: settings.locked(),
    })
}

pub fn ticking_state(state: TickState) -> PacketPayload {
    PacketPayload::TickingState(ClientboundTickingState {
        tick_rate: state.rate(),
        frozen: state.is_frozen(),
    })
}

pub fn ticking_step(steps: u64) -> PacketPayload {
    PacketPayload::TickingStep(ClientboundTickingStep {
        steps: VarInt(i32::try_from(steps).unwrap_or(i32::MAX)),
    })
}

pub fn weather_packets(
    previous: Option<WeatherLevel>,
    current: WeatherLevel,
) -> impl Iterator<Item = PacketPayload> {
    let crossing = match previous {
        Some(previous) => previous.rains() != current.rains(),
        None => current.rains(),
    }
    .then_some(if current.rains() {
        GameEventKind::BeginRaining
    } else {
        GameEventKind::EndRaining
    });
    let changed = |strength: fn(WeatherLevel) -> f32| {
        previous.is_some_and(|previous| strength(previous) != strength(current))
    };
    [
        changed(|level| level.rain).then_some(GameEventKind::RainLevelChange(current.rain)),
        changed(|level| level.thunder)
            .then_some(GameEventKind::ThunderLevelChange(current.thunder)),
        crossing,
        crossing.map(|_| GameEventKind::RainLevelChange(current.rain)),
        crossing.map(|_| GameEventKind::ThunderLevelChange(current.thunder)),
    ]
    .into_iter()
    .flatten()
    .map(|game_event| PacketPayload::GameEvent(ClientboundGameEvent { game_event }))
}
