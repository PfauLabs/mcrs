use bevy_app::{App, AppExit, PluginGroup, Update};
use bevy_ecs::lifecycle::RemovedComponents;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::system::{Local, Query};
use mcrs_minecraft_client_jar::{ClientJar, Progress, english};
use mcrs_minecraft_console::{
    ConsoleAnswer, ConsoleAnswers, ConsoleLines, ConsolePlugin, log_console_answers,
};
use mcrs_minecraft_engine_access::BanList;
use mcrs_minecraft_engine_bridge::Departing;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_channel::CommandCompleted;
use mcrs_minecraft_engine_server::{BoundAddress, run_server_loop_with};
use mcrs_minecraft_engine_session::{PlayerSession, Session};
use mcrs_minecraft_engine_shared::{GameProfile, OpList, OpListEntry};
use mcrs_minecraft_lang::Language;
use mcrs_minecraft_probe_trace::Target;
use mcrs_minecraft_profile::offline_player_uuid;
use mcrs_minecraft_server::MinecraftServerPlugins;
use mcrs_minecraft_vanilla_access::{AccessCommandsPlugin, AccessPlugin};
use mcrs_minecraft_vanilla_light::LightingPlugin;
use mcrs_minecraft_vanilla_worldgen::WorldGenPlugin;
use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const ASSETS: &str = concat!(env!("MCRS_WORKSPACE_ROOT"), "/assets");

const ANSWER_TIMEOUT: Duration = Duration::from_secs(30);

static ENGLISH: LazyLock<Language> =
    LazyLock::new(|| english(&ClientJar::Installed, &Progress::default()).unwrap());

const QUIET_TICKS: usize = 2;

struct ServerTick {
    at: Instant,
    completions: Vec<PlayerCompletion>,
    busy: bool,
}

struct PlayerCompletion {
    player: String,
    handoffs: usize,
}

pub(crate) struct EmbeddedServer {
    pub(crate) address: SocketAddr,
    lines: flume::Sender<String>,
    answers: flume::Receiver<ConsoleAnswer>,
    ticks: flume::Receiver<ServerTick>,
    stop: Arc<AtomicBool>,
    finished: mpsc::Receiver<()>,
    thread: Option<JoinHandle<()>>,
}

impl EmbeddedServer {
    pub(crate) fn start(target: &Target, banlist: BanList) -> Self {
        let (lines, line_receiver) = flume::unbounded();
        let (answer_sender, answers) = flume::unbounded();
        let (tick_sender, ticks) = flume::unbounded();
        let mut plugins = MinecraftServerPlugins::embedded();
        plugins.core.asset_path = Some(ASSETS.to_owned());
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
                language: ENGLISH.clone(),
                lines: ConsoleLines::Channel(line_receiver),
                answers: ConsoleAnswers::Channel(answer_sender),
            },
        ));
        app.add_systems(
            Update,
            move |mut completed: MessageReader<CommandCompleted>,
                  mut outbound: MessageReader<OutboundPlayerPacket>,
                  mut removed: RemovedComponents<Session>,
                  sessions: Query<(&Session, &GameProfile)>,
                  departing: Query<&Departing>,
                  mut names: Local<HashMap<PlayerSession, String>>,
                  mut disconnected: Local<HashSet<PlayerSession>>| {
                for (session, profile) in &sessions {
                    names
                        .entry(session.0)
                        .or_insert_with(|| profile.username.clone());
                }
                let mut busy = removed.read().count() > 0;
                for packet in outbound.read() {
                    busy = true;
                    if let (PacketTarget::SinglePlayer(session), PacketPayload::Disconnect(_)) =
                        (&packet.target, &packet.data)
                    {
                        disconnected.insert(*session);
                    }
                }
                disconnected
                    .retain(|session| sessions.iter().any(|(present, _)| present.0 == *session));
                let completions = completed
                    .read()
                    .filter_map(|completed| {
                        names.get(&completed.output).map(|player| PlayerCompletion {
                            player: player.clone(),
                            handoffs: completed.handoffs,
                        })
                    })
                    .collect();
                tick_sender
                    .send(ServerTick {
                        at: Instant::now(),
                        completions,
                        busy: busy || !disconnected.is_empty() || !departing.is_empty(),
                    })
                    .ok();
            },
        );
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

    pub(crate) fn console(&self, lines: &[String]) -> anyhow::Result<Vec<String>> {
        self.answers.drain();
        for line in lines {
            self.lines.send(line.clone())?;
        }
        let mut pending = lines.len();
        let mut output = Vec::new();
        while pending > 0 {
            match self.answers.recv_timeout(ANSWER_TIMEOUT)? {
                ConsoleAnswer::Line(line) => output.push(line),
                ConsoleAnswer::Completed(completed) => {
                    pending = pending - 1 + completed.handoffs;
                }
            }
        }
        anyhow::ensure!(
            self.quiet_ticks(Instant::now(), Instant::now() + ANSWER_TIMEOUT),
            "the server did not go quiet after the console lines"
        );
        Ok(output)
    }

    pub(crate) fn await_command_completion(
        &self,
        player: &str,
        since: Instant,
        deadline: Instant,
    ) -> bool {
        let mut pending = 1usize;
        while pending > 0 {
            let Ok(tick) = self.ticks.recv_deadline(deadline) else {
                return false;
            };
            if tick.at < since {
                continue;
            }
            for completion in tick.completions {
                if completion.player == player {
                    pending = pending
                        .saturating_sub(1)
                        .saturating_add(completion.handoffs);
                }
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

    pub(crate) fn stop(self) {
        self.stop.store(true, Ordering::Relaxed);
        self.wait_for_exit();
    }

    pub(crate) fn wait_for_exit(mut self) {
        self.finished
            .recv_timeout(ANSWER_TIMEOUT)
            .expect("the embedded server did not stop after AppExit");
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

impl Drop for EmbeddedServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
