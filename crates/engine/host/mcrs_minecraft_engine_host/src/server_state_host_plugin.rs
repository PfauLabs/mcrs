use bevy_app::{App, First, Plugin, Update};
use bevy_ecs::message::MessageUpdateSystems;
use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_engine_dimension::{GameRules, RunningDimensions};
use mcrs_minecraft_engine_tick::{TickPace, TickState};

use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketTarget, to_target};
use mcrs_minecraft_engine_shared::{ServerEdit, Weather, WorldDifficulty, weather_packets};

use crate::host_notice_systems::HostNoticeSystems;

pub struct ServerStateHostPlugin;

impl Plugin for ServerStateHostPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameRules>();
        app.init_resource::<Weather>();
        app.init_resource::<WorldDifficulty>();
        app.add_systems(
            First,
            project_tick_state
                .run_if(resource_exists::<TickPace>)
                .after(MessageUpdateSystems),
        );
        app.add_observer(apply_host_edit);
        app.configure_sets(
            Update,
            (
                HostNoticeSystems::OnlineCount,
                HostNoticeSystems::Reports,
                HostNoticeSystems::TickState,
                HostNoticeSystems::Difficulty,
            )
                .chain(),
        );
        app.add_systems(
            Update,
            (
                announce_tick_state
                    .run_if(resource_exists::<TickPace>)
                    .in_set(HostNoticeSystems::TickState),
                announce_difficulty
                    .run_if(resource_changed::<WorldDifficulty>)
                    .in_set(HostNoticeSystems::Difficulty),
            ),
        );
        app.add_systems(
            Update,
            announce_weather
                .run_if(resource_changed::<Weather>)
                .after(HostNoticeSystems::Difficulty),
        );
    }
}

fn project_tick_state(
    pace: Res<TickPace>,
    state: Option<ResMut<TickState>>,
    mut commands: Commands,
) {
    match state {
        Some(mut state) => {
            state.set_if_neq(pace.state());
        }
        None => commands.insert_resource(pace.state()),
    }
}

fn announce_tick_state(
    mut pace: ResMut<TickPace>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    if pace.bypass_change_detection().take_state_change() {
        packets.write(to_target(
            PacketTarget::AllPlayers,
            mcrs_minecraft_engine_shared::ticking_state(pace.state()),
        ));
    }
    if let Some(steps) = pace.bypass_change_detection().take_steps_change() {
        packets.write(to_target(
            PacketTarget::AllPlayers,
            mcrs_minecraft_engine_shared::ticking_step(steps),
        ));
    }
}

fn announce_weather(
    weather: Res<Weather>,
    dimensions: Option<Res<RunningDimensions>>,
    mut sent: Local<Option<WeatherLevel>>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    let current = weather.level;
    let Some(previous) = sent.replace(current) else {
        return;
    };
    let weather_dimensions = dimensions
        .iter()
        .flat_map(|dimensions| dimensions.iter())
        .filter(|dimension| dimension.has_weather);
    for dimension in weather_dimensions {
        for packet in weather_packets(Some(previous), current) {
            packets.write(to_target(PacketTarget::AllInDim(dimension.label), packet));
        }
    }
}

fn announce_difficulty(
    difficulty: Res<WorldDifficulty>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    packets.write(to_target(
        PacketTarget::AllPlayers,
        mcrs_minecraft_engine_shared::change_difficulty(difficulty.0),
    ));
}

pub(crate) fn apply_host_edit(edit: On<ServerEdit>, world: DeferredWorld) {
    mcrs_minecraft_engine_shared::apply_edit(world, *edit.event());
}
