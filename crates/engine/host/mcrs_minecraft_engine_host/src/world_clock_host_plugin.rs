use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_registries::WorldClockSystems;
use mcrs_minecraft_engine_shared::WallClockPlugin;
use mcrs_minecraft_engine_tick::{GameTickSystems, pause_ends, tick_runs_normally};
use mcrs_minecraft_environment::{AdvanceTime, WorldClocks};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetTime;

use mcrs_minecraft_engine_bus::{
    EditClock, GameTime, OutboundPlayerPacket, PacketPayload, PacketTarget, clock_update,
    count_game_tick, set_time_payload, to_target,
};

pub struct WorldClockHostPlugin;

impl Plugin for WorldClockHostPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameTime>()
            .init_resource::<AdvanceTime>();
        if !app.is_plugin_added::<WallClockPlugin>() {
            app.add_plugins(WallClockPlugin);
        }
        app.add_systems(
            FixedUpdate,
            count_game_tick
                .run_if(tick_runs_normally)
                .in_set(GameTickSystems),
        );
        app.configure_sets(
            FixedUpdate,
            WorldClockSystems
                .run_if(tick_runs_normally)
                .run_if(resource_equals(AdvanceTime(true)))
                .in_set(GameTickSystems),
        );
        app.add_systems(FixedUpdate, advance_clocks.in_set(WorldClockSystems));
        app.add_systems(
            FixedUpdate,
            send_time_after_pause
                .run_if(pause_ends)
                .before(count_game_tick)
                .before(WorldClockSystems),
        );
        app.add_systems(
            FixedUpdate,
            send_every_clock
                .after(count_game_tick)
                .after(WorldClockSystems)
                .run_if(resource_changed::<AdvanceTime>),
        );
        app.add_observer(apply_clock_edit);
    }
}

fn advance_clocks(mut clocks: ResMut<WorldClocks>) {
    for (_, state) in clocks.iter_mut() {
        state.advance();
    }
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
