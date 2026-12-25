use std::collections::VecDeque;

use bevy_app::{App, Plugin, Update};
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::common_conditions::run_once;
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_engine_bridge::DimInputs;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_channel::{CommandHandoff, SourceState, ToDim};
use mcrs_minecraft_engine_dimension::RunningDimensions;
use mcrs_minecraft_engine_session::PlayerSession;

use mcrs_minecraft_game_registries::chat_type::decorate;
use mcrs_minecraft_registries::{CurrentRegistries, Registries};
use mcrs_minecraft_text::{RawText, Text};

use crate::answer_log::{AnswerSink, ConsoleAnswers};
use crate::console_lines::{ConsoleLines, spawn_console_thread};

const MAX_LINES_PER_TICK: usize = 2_000;

const NOT_SECURE_MARK: &str = "[Not Secure] ";

pub struct ConsolePlugin {
    pub lines: ConsoleLines,
    pub answers: ConsoleAnswers,
}

impl Plugin for ConsolePlugin {
    fn build(&self, app: &mut App) {
        let log = match AnswerSink::new(self.answers.clone()) {
            Ok(log) => log,
            Err(error) => {
                tracing::error!(%error, "the console log did not start; the server runs without a console");
                return;
            }
        };
        let receive = match &self.lines {
            ConsoleLines::StandardInput => {
                let (send, receive) = flume::unbounded();
                if let Err(error) = spawn_console_thread(send) {
                    tracing::error!(%error, "the console did not start; no command line runs from the standard input");
                    return;
                }
                receive
            }
            ConsoleLines::Channel(receive) => receive.clone(),
        };
        app.insert_resource(Console {
            receive,
            pending: VecDeque::new(),
            log,
        });
        app.add_systems(
            Update,
            (
                log_open_console.run_if(overworld_runs.and_then(run_once)),
                send_console_lines.run_if(console_has_lines),
            ),
        );
    }
}

#[derive(Resource)]
struct Console {
    receive: flume::Receiver<String>,
    pending: VecDeque<String>,
    log: AnswerSink,
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn console_has_lines(console: Res<Console>) -> bool {
    !console.pending.is_empty() || !console.receive.is_empty()
}

fn overworld(running: &RunningDimensions) -> Option<Entity> {
    running
        .iter()
        .find(|dimension| dimension.key == OVERWORLD)
        .map(|dimension| dimension.label)
}

fn overworld_runs(running: Option<Res<RunningDimensions>>) -> bool {
    running.is_some_and(|running| overworld(&running).is_some())
}

fn log_open_console() {
    tracing::info!("the console takes commands");
}

fn send_console_lines(
    mut console: ResMut<Console>,
    running: Option<Res<RunningDimensions>>,
    mut inputs: ResMut<DimInputs>,
) {
    let console = &mut *console;
    console.pending.extend(console.receive.try_iter());
    if console.pending.is_empty() {
        return;
    }
    let Some(overworld) = running.as_deref().and_then(overworld) else {
        return;
    };
    let count = console.pending.len().min(MAX_LINES_PER_TICK);
    for line in console.pending.drain(..count) {
        let handoff = CommandHandoff::single(
            overworld,
            PlayerSession::SERVER,
            line,
            SourceState::server(overworld),
            0,
        );
        if !inputs.send_control(overworld, ToDim::Command(Box::new(handoff))) {
            tracing::error!("the overworld takes no input; a console line is lost");
        }
    }
}

pub fn log_console_answers(world: &mut World) {
    if !world.contains_resource::<Console>() {
        return;
    }
    if let Err(error) = world.run_system_cached(log_answers) {
        tracing::error!(%error, "the console answers were not written");
    }
}

fn log_answers(
    mut packets: MessageReader<OutboundPlayerPacket>,
    registries: Option<Res<CurrentRegistries>>,
    mut console: ResMut<Console>,
) {
    let registries = registries.as_deref().map(|registries| &**registries);
    for packet in packets.read() {
        let mark = match &packet.target {
            PacketTarget::AllPlayers => Some(NOT_SECURE_MARK),
            PacketTarget::SinglePlayer(PlayerSession::SERVER) => None,
            PacketTarget::PlayerSet(set) if set.contains(&PlayerSession::SERVER) => None,
            _ => continue,
        };
        let (content, decoration) = match &packet.data {
            PacketPayload::SystemChat(chat) if !chat.overlay => (chat.content.to_text().ok(), None),
            PacketPayload::PlayerChat(chat) => (
                match &chat.unsigned_content {
                    Some(content) => content.to_text().ok(),
                    None => Some(Text::text(chat.content.clone())),
                },
                Some((chat.chat_type.0, &chat.sender_name, &chat.target_name)),
            ),
            PacketPayload::DisguisedChat(chat) => (
                chat.message.to_text().ok(),
                Some((chat.chat_type.0, &chat.sender_name, &chat.target_name)),
            ),
            _ => continue,
        };
        let line = match decoration {
            Some((chat_type, sender, target)) => content.and_then(|content| {
                chat_line(
                    registries,
                    chat_type,
                    mark,
                    sender,
                    target.as_ref(),
                    content,
                )
            }),
            None => content,
        };
        if let Some(line) = line {
            console.log.push(line);
        } else {
            tracing::error!("a chat message for the console does not decode");
        }
    }
    console.log.flush();
}

fn chat_line(
    registries: Option<&Registries>,
    chat_type: u32,
    mark: Option<&'static str>,
    sender: &RawText<'_>,
    target: Option<&RawText<'_>>,
    content: Text,
) -> Option<Text> {
    let sender = sender.to_text().ok()?;
    let target = target.map(RawText::to_text).transpose().ok()?;
    let decorated = decorate(registries, chat_type, &sender, target.as_ref(), content);
    Some(match mark {
        Some(mark) => Text::text(mark) + decorated,
        None => decorated,
    })
}
