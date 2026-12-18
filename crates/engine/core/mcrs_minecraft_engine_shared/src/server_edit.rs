use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_tick::{PaceEdit, TickPace};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundTickingState, ClientboundTickingStep,
};

use mcrs_minecraft_engine_dimension::GameRules;

use mcrs_minecraft_engine_bus::PacketPayload;

#[derive(Event, Clone, Copy, Debug, PartialEq)]
pub enum ServerEdit {
    GameRule { rule: GameRule, value: i32 },
    ClearWeather { ticks: u32 },
    RainWeather { ticks: u32 },
    ThunderWeather { ticks: u32 },
    Pace(PaceEdit),
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Weather {
    pub clear_ticks: u32,
    pub rain_ticks: u32,
    pub thunder_ticks: u32,
    pub raining: bool,
    pub thundering: bool,
}

pub fn apply_edit(world: &mut World, edit: ServerEdit) {
    match edit {
        ServerEdit::GameRule { rule, value } => {
            if let Some(mut rules) = world.get_resource_mut::<GameRules>() {
                rules.set(rule, value);
            }
        }
        ServerEdit::ClearWeather { ticks } => {
            if let Some(mut weather) = world.get_resource_mut::<Weather>() {
                *weather = Weather {
                    clear_ticks: ticks,
                    ..Weather::default()
                };
            }
        }
        ServerEdit::RainWeather { ticks } => {
            if let Some(mut weather) = world.get_resource_mut::<Weather>() {
                *weather = Weather {
                    clear_ticks: 0,
                    rain_ticks: ticks,
                    thunder_ticks: ticks,
                    raining: true,
                    thundering: false,
                };
            }
        }
        ServerEdit::ThunderWeather { ticks } => {
            if let Some(mut weather) = world.get_resource_mut::<Weather>() {
                *weather = Weather {
                    clear_ticks: 0,
                    rain_ticks: ticks,
                    thunder_ticks: ticks,
                    raining: true,
                    thundering: true,
                };
            }
        }
        ServerEdit::Pace(edit) => {
            if let Some(mut pace) = world.get_resource_mut::<TickPace>() {
                pace.edit(edit);
            }
        }
    }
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
