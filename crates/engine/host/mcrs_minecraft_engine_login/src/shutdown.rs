use bevy_app::{App, AppExit, Plugin, PostUpdate, Update};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::query::{With, Without};
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::{not, resource_exists};
use bevy_ecs::system::{Commands, Local, Query, ResMut};
use mcrs_minecraft_engine_bridge::{Departing, HostAnchorRef};
use mcrs_minecraft_engine_bus::{
    DisconnectCause, OutboundPlayerPacket, PacketPayload, PacketTarget, to_target,
};
use mcrs_minecraft_engine_cells::DimCells;
use mcrs_minecraft_engine_channel::ShutdownRequest;
use mcrs_minecraft_engine_connection::{
    NetworkSet, PreGamePass, ServerSideConnection, add_pre_game_pass,
};
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_host::{WorldStateSources, WorldStateWriter};
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_text::Text;
use tokio::sync::oneshot;

pub struct ShutdownPlugin;

impl Plugin for ShutdownPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ShutdownRequest>();
        app.init_resource::<GameRules>();
        app.add_systems(PostUpdate, shutdown_system.run_if(shutdown_requested));
        add_pre_game_pass(app);
        app.configure_sets(
            PreGamePass,
            NetworkSet::AnswerClients.run_if(not(shutdown_requested)),
        );
        app.add_systems(
            Update,
            forward_shutdown.run_if(resource_exists::<ShutdownSignal>),
        );
    }
}

#[derive(Resource)]
pub struct ShutdownSignal(oneshot::Receiver<()>);

impl ShutdownSignal {
    #[must_use]
    pub fn new(receiver: oneshot::Receiver<()>) -> Self {
        Self(receiver)
    }
}

fn forward_shutdown(
    mut signal: ResMut<ShutdownSignal>,
    mut commands: Commands,
    mut requests: MessageWriter<ShutdownRequest>,
) {
    if matches!(
        signal.0.try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    ) {
        return;
    }
    requests.write(ShutdownRequest);
    commands.remove_resource::<ShutdownSignal>();
}

#[derive(Default)]
enum ShutdownPhase {
    #[default]
    Running,
    Draining,
    SavingLast,
    WritingHostState {
        failed: bool,
    },
    Done,
}

fn shutdown_reason() -> Text {
    Text::translate("multiplayer.disconnect.server_shutdown", Vec::new())
}

fn shutdown_requested(requests: MessageReader<ShutdownRequest>, mut seen: Local<bool>) -> bool {
    if !requests.is_empty() {
        *seen = true;
    }
    *seen
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "builds the disconnect text and the host state snapshot only while the server shuts down"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(5))]
fn shutdown_system(
    requests: MessageReader<ShutdownRequest>,
    mut phase: Local<ShutdownPhase>,
    mut strangers: Query<(Entity, &mut ServerSideConnection), Without<HostAnchorRef>>,
    players: Query<(), (With<ServerSideConnection>, With<HostAnchorRef>)>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    departing: Query<(), With<Departing>>,
    mut commands: Commands,
    mut cells: Option<ResMut<DimCells>>,
    sources: WorldStateSources,
    mut writer: Option<ResMut<WorldStateWriter>>,
    mut exit: MessageWriter<AppExit>,
) {
    if matches!(*phase, ShutdownPhase::Running) && !requests.is_empty() {
        if let Some(cells) = &mut cells {
            cells.request_save_all();
        }
        *phase = ShutdownPhase::Draining;
    }
    let cause = DisconnectCause::Shutdown;
    for (entity, mut stranger) in &mut strangers {
        stranger.kick(commands.entity(entity), cause, &shutdown_reason(), &NoNames);
    }
    if !players.is_empty() {
        packets.write(to_target(
            PacketTarget::AllPlayers,
            PacketPayload::Disconnect {
                cause,
                reason: shutdown_reason(),
            },
        ));
    }
    if matches!(*phase, ShutdownPhase::Draining)
        && strangers.is_empty()
        && players.is_empty()
        && departing.is_empty()
    {
        if let Some(cells) = &mut cells {
            cells.request_last_save();
        }
        *phase = ShutdownPhase::SavingLast;
    }
    if matches!(*phase, ShutdownPhase::SavingLast) {
        let failed = cells.as_ref().is_some_and(|cells| cells.save_failed());
        let saved = cells.as_ref().is_none_or(|cells| cells.save_complete());
        if saved {
            if let Some(writer) = &mut writer
                && let Some(write) = sources.snapshot()
            {
                writer.submit(write);
            }
            *phase = ShutdownPhase::WritingHostState { failed };
        }
    }
    if let ShutdownPhase::WritingHostState { failed } = *phase {
        let write_failed = match &mut writer {
            Some(writer) => {
                writer.reap();
                writer.is_idle().then(|| writer.failed())
            }
            None => Some(false),
        };
        if let Some(write_failed) = write_failed {
            exit.write(if failed || write_failed {
                AppExit::error()
            } else {
                AppExit::Success
            });
            *phase = ShutdownPhase::Done;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_engine_bus::GameTime;
    use mcrs_minecraft_engine_dimension::{WorldSave, WorldSource};
    use mcrs_minecraft_engine_host::{OpenedLevel, ServerStateHostPlugin, WorldStatePlugin};
    use mcrs_minecraft_engine_session::PlayerSession;
    use mcrs_minecraft_engine_shared::GameProfile;
    use mcrs_minecraft_environment::WorldClocks;
    use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
    use mcrs_minecraft_profile::ProfileProperties;
    use mcrs_minecraft_protocol::uuid::Uuid;
    use mcrs_minecraft_save::LevelDat;

    #[test]
    fn a_shutdown_request_exits_the_app() {
        let mut app = App::new();
        app.add_message::<OutboundPlayerPacket>();
        app.add_plugins(ShutdownPlugin);
        app.world_mut().write_message(ShutdownRequest);
        app.update();
        assert_eq!(app.should_exit(), Some(AppExit::Success));
    }

    #[test]
    fn the_last_shutdown_writes_the_host_state() {
        let dir = std::env::temp_dir().join(format!("mcrs-shutdown-world-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = app_with_loaded_host_state(&dir);
        app.world_mut().write_message(ShutdownRequest);
        update_until_exit(&mut app);
        assert_eq!(app.should_exit(), Some(AppExit::Success));
        let level = mcrs_minecraft_save::read_level_dat(&dir).unwrap();
        assert_eq!(level.level_name, "world");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_app_waits_for_a_departing_player() {
        let mut app = App::new();
        app.add_message::<OutboundPlayerPacket>();
        app.add_plugins(ShutdownPlugin);
        let player = app
            .world_mut()
            .spawn(Departing {
                dim: Entity::PLACEHOLDER,
                session: PlayerSession(1),
                profile: GameProfile {
                    id: Uuid::nil(),
                    username: String::new(),
                    properties: ProfileProperties::default(),
                },
            })
            .id();
        app.world_mut().write_message(ShutdownRequest);

        app.update();
        assert_eq!(app.should_exit(), None);

        app.world_mut().despawn(player);
        app.update();
        assert_eq!(app.should_exit(), Some(AppExit::Success));
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_host_file_write_fails_the_exit() {
        use std::os::unix::fs::PermissionsExt;
        let dir =
            std::env::temp_dir().join(format!("mcrs-shutdown-readonly-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let probe = dir.join("probe");
        if std::fs::write(&probe, b"").is_ok() {
            let _ = std::fs::remove_file(probe);
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
            let _ = std::fs::remove_dir_all(dir);
            return;
        }
        let mut app = app_with_loaded_host_state(&dir);
        app.world_mut().write_message(ShutdownRequest);
        update_until_exit(&mut app);
        assert_eq!(app.should_exit(), Some(AppExit::error()));
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    fn app_with_loaded_host_state(dir: &std::path::Path) -> App {
        let mut app = App::new();
        app.add_message::<OutboundPlayerPacket>();
        app.insert_resource(WorldSource(dir.to_path_buf()));
        app.insert_resource(WorldSave(dir.to_path_buf()));
        app.insert_resource(OpenedLevel(LevelDat::default()));
        app.init_resource::<GameTime>();
        app.init_resource::<WorldClocks>();
        app.add_plugins((ShutdownPlugin, ServerStateHostPlugin, WorldStatePlugin));
        app
    }

    fn update_until_exit(app: &mut App) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while app.should_exit().is_none() && std::time::Instant::now() < deadline {
            app.update();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn a_shutdown_without_a_loaded_host_state_keeps_the_saved_game_rules() {
        let dir = std::env::temp_dir().join(format!("mcrs-shutdown-rules-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut saved = mcrs_minecraft_save::GameRules::default();
        saved.set(GameRule::RandomTickSpeed, 7);
        mcrs_minecraft_save::write_game_rules(&dir, &saved).unwrap();
        let mut app = App::new();
        app.add_message::<OutboundPlayerPacket>();
        app.add_plugins(ShutdownPlugin);
        app.insert_resource(WorldSave(dir.clone()));
        app.world_mut().write_message(ShutdownRequest);
        update_until_exit(&mut app);
        assert_eq!(app.should_exit(), Some(AppExit::Success));
        let read = mcrs_minecraft_save::read_game_rules(&dir).unwrap();
        assert_eq!(read.get(GameRule::RandomTickSpeed), Some(7));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
