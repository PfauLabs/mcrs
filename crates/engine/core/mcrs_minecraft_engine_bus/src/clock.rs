use crate::PacketPayload;
use bevy_ecs::prelude::{Event, Resource};
use core::time::Duration;
use mcrs_minecraft_environment::{ClockEdit, ClockTime, WorldClocks};
use mcrs_minecraft_environment_key::registry_keys::WorldClock;
use mcrs_minecraft_protocol::{VarInt, VarLong};
use mcrs_minecraft_protocol_clientbound::clientbound::{ClientboundSetTime, ClockUpdate};
use mcrs_minecraft_resource_id::Id;

#[derive(Event, Clone, Copy, Debug, PartialEq)]
pub struct EditClock {
    pub clock: Id<WorldClock>,
    pub edit: ClockEdit,
}

#[derive(
    Resource, Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize,
)]
pub struct GameTime(pub i64);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WallClock {
    pub unix_millis: u64,
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WallClockStart {
    pub unix_millis: u64,
}

impl WallClockStart {
    #[must_use]
    pub fn after(self, elapsed: Duration) -> WallClock {
        let elapsed = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
        WallClock {
            unix_millis: self.unix_millis.saturating_add(elapsed),
        }
    }
}

#[must_use]
pub fn clock_update(clock: Id<WorldClock>, state: &ClockTime, advance_time: bool) -> ClockUpdate {
    ClockUpdate {
        clock: VarInt(i32::from(clock.number())),
        total_ticks: VarLong(state.total_ticks),
        partial_tick: state.partial_tick,
        rate: if state.paused || !advance_time {
            0.0
        } else {
            state.rate
        },
    }
}

#[must_use]
pub fn set_time_payload(
    game_time: GameTime,
    clocks: &WorldClocks,
    advance_time: bool,
) -> PacketPayload {
    PacketPayload::SetTime(ClientboundSetTime {
        game_time: game_time.0,
        clocks: clocks
            .iter()
            .map(|(clock, state)| clock_update(clock, state, advance_time))
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clock_that_does_not_advance_goes_out_with_rate_zero() {
        let clock = Id::<WorldClock>::checked(1, 3).unwrap();
        let state = |paused| ClockTime {
            total_ticks: 5,
            partial_tick: 0.25,
            rate: 2.0,
            paused,
        };
        for (paused, advance_time, rate) in
            [(false, true, 2.0), (true, true, 0.0), (false, false, 0.0)]
        {
            assert_eq!(
                clock_update(clock, &state(paused), advance_time),
                ClockUpdate {
                    clock: VarInt(1),
                    total_ticks: VarLong(5),
                    partial_tick: 0.25,
                    rate,
                },
                "paused {paused}, advance_time {advance_time}"
            );
        }
    }
}
