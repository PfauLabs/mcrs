use bevy_app::{App, AppExit, PluginGroup, Update};
use bevy_ecs::message::MessageWriter;
use mcrs_minecraft_client_jar::{ClientJar, Progress, english};
use mcrs_minecraft_console::{
    ConsoleAnswer, ConsoleAnswers, ConsoleLines, ConsolePlugin, log_console_answers,
};
use mcrs_minecraft_engine_access::BanList;
use mcrs_minecraft_engine_server::{BoundAddress, run_server_loop_with};
use mcrs_minecraft_engine_shared::{OpList, OpListEntry};
use mcrs_minecraft_lang::Language;
use mcrs_minecraft_probe_trace::Target;
use mcrs_minecraft_profile::offline_player_uuid;
use mcrs_minecraft_server::MinecraftServerPlugins;
use mcrs_minecraft_vanilla_access::{AccessCommandsPlugin, AccessPlugin};
use mcrs_minecraft_vanilla_light::LightingPlugin;
use mcrs_minecraft_vanilla_worldgen::WorldGenPlugin;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

const ASSETS: &str = concat!(env!("MCRS_WORKSPACE_ROOT"), "/assets");

const ANSWER_TIMEOUT: Duration = Duration::from_secs(30);

static ENGLISH: LazyLock<Language> =
    LazyLock::new(|| english(&ClientJar::Installed, &Progress::default()).unwrap());

pub(crate) struct EmbeddedServer {
    pub(crate) address: SocketAddr,
    lines: flume::Sender<String>,
    answers: flume::Receiver<ConsoleAnswer>,
    stop: Arc<AtomicBool>,
    finished: mpsc::Receiver<()>,
    thread: Option<JoinHandle<()>>,
}

impl EmbeddedServer {
    pub(crate) fn start(target: &Target, banlist: BanList) -> Self {
        let (lines, line_receiver) = flume::unbounded();
        let (answer_sender, answers) = flume::unbounded();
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
        Ok(output)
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
