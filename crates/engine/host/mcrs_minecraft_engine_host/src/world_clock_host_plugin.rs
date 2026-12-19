use std::time::{SystemTime, UNIX_EPOCH};

use bevy_app::{App, First, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_registries::WorldClockSystems;
use mcrs_minecraft_engine_tick::{GameTickSystems, pause_ends, tick_runs_normally};
use mcrs_minecraft_environment::{AdvanceTime, WorldClocks};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetTime;

use mcrs_minecraft_engine_bus::{
    EditClock, GameTime, OutboundPlayerPacket, PacketPayload, PacketTarget, WallClock,
    clock_update, set_time_payload, to_target,
};

pub struct WorldClockHostPlugin;

impl Plugin for WorldClockHostPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameTime>();
        app.init_resource::<WallClock>();
        app.add_systems(First, read_wall_clock);
        app.add_systems(
            FixedUpdate,
            advance_game_time
                .run_if(tick_runs_normally)
                .in_set(GameTickSystems),
        );
        app.configure_sets(
            FixedUpdate,
            WorldClockSystems
                .run_if(tick_runs_normally)
                .in_set(GameTickSystems),
        );
        app.add_systems(
            FixedUpdate,
            send_time_after_pause
                .run_if(pause_ends)
                .before(advance_game_time)
                .before(WorldClockSystems),
        );
        app.add_systems(
            FixedUpdate,
            send_every_clock
                .after(advance_game_time)
                .after(WorldClockSystems)
                .run_if(resource_changed::<AdvanceTime>),
        );
        app.add_observer(apply_clock_edit);
    }
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::missed_set_if_neq,
        reason = "the counter changes on every write, so a comparison never skips one"
    )
)]
fn advance_game_time(mut time: ResMut<GameTime>) {
    time.0 = time.0.saturating_add(1);
}

fn read_wall_clock(mut clock: ResMut<WallClock>) {
    let unix_millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        });
    clock.set_if_neq(WallClock { unix_millis });
}

fn send_every_clock(
    clocks: Res<WorldClocks>,
    advance_time: Res<AdvanceTime>,
    game_time: Res<GameTime>,
    mut sent: Local<Option<bool>>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
) {
    let before = sent.replace(advance_time.0);
    if before.is_none_or(|before| before == advance_time.0) {
        return;
    }
    if clocks.is_empty() {
        return;
    }
    writer.write(to_target(
        PacketTarget::AllPlayers,
        set_time_payload(*game_time, &clocks, advance_time.0),
    ));
}

fn send_time_after_pause(
    clocks: Res<WorldClocks>,
    advance_time: Res<AdvanceTime>,
    game_time: Res<GameTime>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
) {
    writer.write(to_target(
        PacketTarget::AllPlayers,
        set_time_payload(*game_time, &clocks, advance_time.0),
    ));
}

fn apply_clock_edit(
    edit: On<EditClock>,
    mut clocks: ResMut<WorldClocks>,
    advance_time: Res<AdvanceTime>,
    game_time: Res<GameTime>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
) {
    let Some(state) = clocks.get_mut(edit.clock) else {
        tracing::warn!(clock = ?edit.clock, "a dimension edits a clock the server does not hold");
        return;
    };
    state.apply(edit.edit);
    writer.write(to_target(
        PacketTarget::AllPlayers,
        PacketPayload::SetTime(ClientboundSetTime {
            game_time: game_time.0,
            clocks: vec![clock_update(edit.clock, state, advance_time.0)],
        }),
    ));
}
