use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;
use mcrs_minecraft_core::{DifficultyEdit, DifficultySettings};
use mcrs_minecraft_engine_tick::{PaceEdit, TickPace};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundChangeDifficulty, ClientboundTickingState, ClientboundTickingStep,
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

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Weather {
    pub clear_ticks: u32,
    pub rain_ticks: u32,
    pub thunder_ticks: u32,
    pub raining: bool,
    pub thundering: bool,
}

pub fn apply_edit(mut world: DeferredWorld, edit: ServerEdit) -> Option<PacketPayload> {
    match edit {
        ServerEdit::GameRule { rule, value } => {
            if let Some(mut rules) = world.get_resource_mut::<GameRules>() {
                rules.set(rule, value);
            }
            None
        }
        ServerEdit::ClearWeather { ticks } => {
            if let Some(mut weather) = world.get_resource_mut::<Weather>() {
                weather.set_if_neq(Weather {
                    clear_ticks: ticks,
                    ..Weather::default()
                });
            }
            None
        }
        ServerEdit::Pace(edit) => {
            if let Some(mut pace) = world.get_resource_mut::<TickPace>() {
                pace.edit(edit);
            }
            None
        }
        ServerEdit::Difficulty(edit) => {
            let mut current = world.get_resource_mut::<WorldDifficulty>()?;
            let next = current.0.apply(edit)?;
            current.set_if_neq(WorldDifficulty(next));
            Some(change_difficulty(next))
        }
    }
}

pub fn change_difficulty(settings: DifficultySettings) -> PacketPayload {
    PacketPayload::ChangeDifficulty(ClientboundChangeDifficulty {
        difficulty: settings.difficulty(),
        locked: settings.locked(),
    })
}

pub fn ticking_state(pace: &TickPace) -> PacketPayload {
    PacketPayload::TickingState(ClientboundTickingState {
        tick_rate: pace.rate(),
        frozen: pace.is_frozen(),
    })
}

pub fn ticking_step(steps: u64) -> PacketPayload {
    PacketPayload::TickingStep(ClientboundTickingStep {
        steps: VarInt(i32::try_from(steps).unwrap_or(i32::MAX)),
    })
}
