use std::collections::VecDeque;

use bevy_app::{App, Plugin, Update};
use bevy_ecs::prelude::*;
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_engine_bridge::DimInputs;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_channel::{CommandCompleted, CommandHandoff, SourceState, ToDim};
use mcrs_minecraft_engine_dimension::RunningDimensions;
use mcrs_minecraft_engine_session::PlayerSession;

use mcrs_minecraft_game_registries::chat_type::ChatType;
use mcrs_minecraft_lang::Language;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_text::{RawText, Text};

use crate::answer_log::{AnswerSink, ConsoleAnswer, ConsoleAnswers};
use crate::console_lines::{ConsoleLines, spawn_console_thread};

const MAX_LINES_PER_TICK: usize = 2_000;

const NOT_SECURE_MARK: &str = "[Not Secure] ";

pub struct ConsolePlugin {
    pub language: Language,
    pub lines: ConsoleLines,
    pub answers: ConsoleAnswers,
}

impl Plugin for ConsolePlugin {
    fn build(&self, app: &mut App) {
        let log = match AnswerSink::new(self.language.clone(), self.answers.clone()) {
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
        app.add_systems(Update, send_console_lines.run_if(console_has_lines));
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
    let Some(overworld) = running
        .as_deref()
        .and_then(|running| running.iter().find(|dimension| dimension.key == OVERWORLD))
        .map(|dimension| dimension.label)
    else {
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
    mut completions: MessageReader<CommandCompleted>,
    registries: Option<Res<CurrentRegistries>>,
    mut console: ResMut<Console>,
) {
    let chat_types = registries
        .as_deref()
        .and_then(|registries| registries.registry::<ChatType>());
    for packet in packets.read() {
        let mark = match packet.target {
            PacketTarget::AllPlayers => Some(NOT_SECURE_MARK),
            PacketTarget::SinglePlayer(PlayerSession::SERVER) => None,
            _ => continue,
        };
        let line = match &packet.data {
            PacketPayload::SystemChat(chat) if !chat.overlay => Some(chat.content.clone()),
            PacketPayload::PlayerChat(chat) => match &chat.unsigned_content {
                Some(content) => content.to_text().ok(),
                None => Some(Text::text(chat.content.clone())),
            }
            .and_then(|content| {
                let decoration = chat_types
                    .and_then(|types| types.values().get(usize::try_from(chat.chat_type.0).ok()?));
                chat_line(
                    decoration,
                    mark,
                    &chat.sender_name,
                    chat.target_name.as_ref(),
                    content,
                )
            }),
            PacketPayload::DisguisedChat(chat) => chat.message.to_text().ok().and_then(|content| {
                let decoration = chat_types
                    .and_then(|types| types.values().get(usize::try_from(chat.chat_type.0).ok()?));
                chat_line(
                    decoration,
                    mark,
                    &chat.sender_name,
                    chat.target_name.as_ref(),
                    content,
                )
            }),
            _ => continue,
        };
        if let Some(line) = line {
            console.log.push(ConsoleAnswer::Line(line));
        } else {
            tracing::error!("a chat message for the console does not decode");
        }
    }
    for completed in completions.read() {
        if completed.output == PlayerSession::SERVER {
            console.log.push(ConsoleAnswer::Completed(*completed));
        }
    }
    console.log.flush();
}

fn chat_line(
    chat_type: Option<&ChatType>,
    mark: Option<&'static str>,
    sender: &RawText<'_>,
    target: Option<&RawText<'_>>,
    content: Text,
) -> Option<RawText<'static>> {
    let sender = sender.to_text().ok()?;
    let target = target.map(RawText::to_text).transpose().ok()?;
    let decorated = match chat_type {
        Some(chat_type) => chat_type.chat.decorate(&sender, target.as_ref(), content),
        None => content,
    };
    let line = match mark {
        Some(mark) => Text::text(mark) + decorated,
        None => decorated,
    };
    RawText::from_text(&line).ok()
}
