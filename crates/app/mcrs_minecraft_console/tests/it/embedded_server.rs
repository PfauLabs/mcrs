use bevy_app::{App, AppExit, PluginGroup, Update};
use bevy_ecs::lifecycle::RemovedComponents;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Local, Query, Res, ResMut};
use mcrs_minecraft_client_jar::{ClientJar, Progress, english};
use mcrs_minecraft_console::{ConsoleAnswers, ConsoleLines, ConsolePlugin, log_console_answers};
use mcrs_minecraft_engine_access::BanList;
use mcrs_minecraft_engine_bridge::{Departing, HostAnchorRef};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_server::{BoundAddress, run_server_loop_with};
use mcrs_minecraft_engine_session::{PlayerSession, Session};
use mcrs_minecraft_engine_shared::{GameProfile, OpList, OpListEntry};
use mcrs_minecraft_lang::Language;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_probe_trace::{Host, PlayerBan, Scenario, Target, Trace};
use mcrs_minecraft_profile::offline_player_uuid;
use mcrs_minecraft_protocol::table::Row;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundChatCommand, ServerboundChatCommandSigned,
};
use mcrs_minecraft_server::MinecraftServerPlugins;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_text_flatten::plain_text;
use mcrs_minecraft_vanilla_access::{AccessCommandsPlugin, AccessPlugin};
use mcrs_minecraft_vanilla_light::LightingPlugin;
use mcrs_minecraft_vanilla_worldgen::WorldGenPlugin;
use std::collections::HashSet;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const ANSWER_TIMEOUT: Duration = Duration::from_secs(30);

static ENGLISH: LazyLock<Language> =
    LazyLock::new(|| english(&ClientJar::Installed, &Progress::default()).unwrap());

const QUIET: Duration = Duration::from_millis(250);

const QUIET_TICKS: usize = 4;

struct ServerTick {
    at: Instant,
    commands: Vec<String>,
    busy: bool,
}

pub(crate) struct EmbeddedServer {
    address: SocketAddr,
    lines: flume::Sender<String>,
    answers: flume::Receiver<Text>,
    ticks: flume::Receiver<ServerTick>,
    stop: Arc<AtomicBool>,
    finished: mpsc::Receiver<()>,
    thread: Option<JoinHandle<()>>,
}

#[derive(Resource)]
struct TickReport(flume::Sender<ServerTick>);

#[derive(Resource, Default)]
struct ReceivedCommands(Vec<String>);

fn note_command<P: Row>(
    event: On<Received<P>>,
    anchors: Query<&HostAnchorRef>,
    profiles: Query<&GameProfile>,
    mut received: ResMut<ReceivedCommands>,
) {
    let sender = anchors
        .get(event.entity)
        .and_then(|anchor| profiles.get(anchor.0));
    if let Ok(profile) = sender {
        received.0.push(profile.username.clone());
    }
}

fn report_tick(
    report: Res<TickReport>,
    mut received: ResMut<ReceivedCommands>,
    mut outbound: MessageReader<OutboundPlayerPacket>,
    mut removed: RemovedComponents<Session>,
    sessions: Query<&Session>,
    departing: Query<&Departing>,
    mut disconnected: Local<HashSet<PlayerSession>>,
) {
    let mut busy = removed.read().count() > 0;
    for packet in outbound.read() {
        busy = true;
        if let (PacketTarget::SinglePlayer(session), PacketPayload::Disconnect { .. }) =
            (&packet.target, &packet.data)
        {
            disconnected.insert(*session);
        }
    }
    disconnected.retain(|session| sessions.iter().any(|present| present.0 == *session));
    report
        .0
        .send(ServerTick {
            at: Instant::now(),
            commands: std::mem::take(&mut received.0),
            busy: busy || !disconnected.is_empty() || !departing.is_empty(),
        })
        .ok();
}

impl EmbeddedServer {
    pub(crate) fn start(target: &Target, banlist: BanList) -> Self {
        Self::start_with(target, banlist, |_| {})
    }

    pub(crate) fn start_with(
        target: &Target,
        banlist: BanList,
        add_plugins: impl FnOnce(&mut App),
    ) -> Self {
        let (lines, line_receiver) = flume::unbounded();
        let (answer_sender, answers) = flume::unbounded();
        let (tick_sender, ticks) = flume::unbounded();
        let mut plugins = MinecraftServerPlugins::embedded();
        plugins.core.asset_path = Some(
            std::fs::canonicalize("../../../assets")
                .unwrap()
                .display()
                .to_string(),
        );
        plugins.network.announce_on_lan = false;
        plugins.worlds.ops = OpList::new(target.operators.iter().map(|name| {
            let owner = OpListEntry::owner(offline_player_uuid(name), name.clone());
            OpListEntry {
                level: target
                    .operator_levels
                    .get(name)
                    .copied()
                    .unwrap_or(owner.level),
                ..owner
            }
        }));
        let mut app = App::new();
        app.add_plugins(
            plugins
                .build()
                .disable::<WorldGenPlugin>()
                .disable::<LightingPlugin>(),
        );
        app.add_plugins((
            AccessPlugin {
                banlist,
                ..Default::default()
            },
            AccessCommandsPlugin,
            ConsolePlugin {
                lines: ConsoleLines::Channel(line_receiver),
                answers: ConsoleAnswers::Channel(answer_sender),
            },
        ));
        app.insert_resource(TickReport(tick_sender));
        app.init_resource::<ReceivedCommands>();
        app.add_observer(note_command::<ServerboundChatCommand<'static>>)
            .add_observer(note_command::<ServerboundChatCommandSigned<'static>>);
        app.add_systems(Update, report_tick);
        add_plugins(&mut app);
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        app.add_systems(Update, move |mut exit: MessageWriter<AppExit>| {
            if stopped.load(Ordering::Relaxed) {
                exit.write(AppExit::Success);
            }
        });
        let address = app.world().resource::<BoundAddress>().0;
        let (finished_send, finished) = mpsc::channel();
        let thread = mcrs_minecraft_engine_server::spawn_server_thread(app, move |app| {
            run_server_loop_with(app, log_console_answers);
            finished_send.send(()).ok();
        })
        .unwrap();
        Self {
            address,
            lines,
            answers,
            ticks,
            stop,
            finished,
            thread: Some(thread),
        }
    }

    pub(crate) fn run(
        &self,
        scenario: &Scenario,
        ban_file: Option<PathBuf>,
    ) -> anyhow::Result<Trace> {
        let mut host = EmbeddedHost {
            server: self,
            ban_file,
        };
        tokio::runtime::Runtime::new()?.block_on(mcrs_minecraft_probe::run(
            scenario,
            self.address,
            QUIET,
            &mut host,
        ))
    }

    pub(crate) fn console(&self, lines: &[String]) -> anyhow::Result<Vec<String>> {
        self.console_until(lines, "say console-end")
    }

    pub(crate) fn console_until(
        &self,
        lines: &[String],
        end_line: &str,
    ) -> anyhow::Result<Vec<String>> {
        self.answers.drain();
        for line in lines {
            self.lines.send(line.clone())?;
        }
        self.lines.send(end_line.to_owned())?;
        let deadline = Instant::now() + ANSWER_TIMEOUT;
        let mut output = Vec::new();
        loop {
            let answer = plain_text(&*ENGLISH, &self.answers.recv_deadline(deadline)?);
            if answer == "[Not Secure] [Server] console-end" {
                break;
            }
            output.push(answer);
        }
        anyhow::ensure!(
            self.quiet_ticks(Instant::now(), deadline),
            "the server did not go quiet after the console lines"
        );
        Ok(output)
    }

    fn await_command_completion(&self, player: &str, since: Instant, deadline: Instant) -> bool {
        loop {
            let Ok(tick) = self.ticks.recv_deadline(deadline) else {
                return false;
            };
            if tick.at >= since && tick.commands.iter().any(|sender| sender == player) {
                break;
            }
        }
        self.quiet_ticks(since, deadline)
    }

    fn quiet_ticks(&self, since: Instant, deadline: Instant) -> bool {
        let mut quiet = 0;
        while quiet < QUIET_TICKS {
            let tick = match self.ticks.recv_deadline(deadline) {
                Ok(tick) => tick,
                Err(flume::RecvTimeoutError::Disconnected) => return true,
                Err(flume::RecvTimeoutError::Timeout) => return false,
            };
            if tick.at < since {
                continue;
            }
            quiet = if tick.busy { 0 } else { quiet + 1 };
        }
        true
    }

    pub(crate) fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.exit().unwrap();
    }

    pub(crate) fn wait_for_exit(mut self) {
        self.exit().unwrap();
    }

    fn exit(&mut self) -> anyhow::Result<()> {
        let Some(thread) = self.thread.take() else {
            return Ok(());
        };
        self.finished
            .recv_timeout(ANSWER_TIMEOUT)
            .map_err(|_| anyhow::anyhow!("the embedded server did not stop after AppExit"))?;
        thread
            .join()
            .map_err(|_| anyhow::anyhow!("the embedded server thread panicked"))
    }
}

impl Drop for EmbeddedServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.exit().ok();
    }
}

struct EmbeddedHost<'a> {
    server: &'a EmbeddedServer,
    ban_file: Option<PathBuf>,
}

impl Host for EmbeddedHost<'_> {
    fn read_player_bans(&mut self) -> anyhow::Result<Vec<PlayerBan>> {
        let Some(ban_file) = &self.ban_file else {
            anyhow::bail!("the embedded server host has no ban file");
        };
        Ok(serde_json::from_slice(&std::fs::read(ban_file)?)?)
    }

    fn read_player_file(&mut self, _player: &str) -> anyhow::Result<NbtCompound> {
        anyhow::bail!("the embedded server host does not read player files")
    }

    fn console(&mut self, lines: &[String]) -> anyhow::Result<Vec<String>> {
        self.server.console(lines)
    }

    fn restart_server(&mut self) -> anyhow::Result<()> {
        anyhow::bail!("the embedded server host does not restart the server")
    }

    fn await_command_completion(
        &mut self,
        player: &str,
        since: Instant,
        deadline: Instant,
    ) -> anyhow::Result<bool> {
        Ok(self
            .server
            .await_command_completion(player, since, deadline))
    }
}
