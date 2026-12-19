use bevy_app::{App, Plugin, Update};
use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_tick::TickPace;

use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketTarget, to_target};
use mcrs_minecraft_engine_shared::{ServerEdit, Weather, WorldDifficulty};

use crate::host_notice_systems::HostNoticeSystems;

pub struct ServerStateHostPlugin;

impl Plugin for ServerStateHostPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameRules>();
        app.init_resource::<Weather>();
        app.init_resource::<WorldDifficulty>();
        app.add_observer(apply_host_edit);
        app.configure_sets(
            Update,
            (
                HostNoticeSystems::OnlineCount,
                HostNoticeSystems::Reports,
                HostNoticeSystems::TickState,
            )
                .chain(),
        );
        app.add_systems(
            Update,
            announce_tick_state
                .run_if(resource_exists::<TickPace>)
                .in_set(HostNoticeSystems::TickState),
        );
    }
}

fn announce_tick_state(
    mut pace: ResMut<TickPace>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    if pace.bypass_change_detection().take_state_change() {
        packets.write(to_target(
            PacketTarget::AllPlayers,
            mcrs_minecraft_engine_shared::ticking_state(&pace),
        ));
    }
    if let Some(steps) = pace.bypass_change_detection().take_steps_change() {
        packets.write(to_target(
            PacketTarget::AllPlayers,
            mcrs_minecraft_engine_shared::ticking_step(steps),
        ));
    }
}

pub(crate) fn apply_host_edit(edit: On<ServerEdit>, mut world: DeferredWorld) {
    if let Some(announcement) =
        mcrs_minecraft_engine_shared::apply_edit(world.reborrow(), *edit.event())
    {
        world.write_message(to_target(PacketTarget::AllPlayers, announcement));
    }
}
