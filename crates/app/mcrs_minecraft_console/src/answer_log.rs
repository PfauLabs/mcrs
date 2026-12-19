use std::io;
use std::thread::JoinHandle;

use mcrs_minecraft_engine_channel::CommandCompleted;
use mcrs_minecraft_lang::Language;
use mcrs_minecraft_text::RawText;

#[derive(Clone)]
pub enum ConsoleAnswers {
    Log,
    Channel(flume::Sender<ConsoleAnswer>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConsoleAnswer {
    Line(String),
    Completed(CommandCompleted),
}

pub(crate) enum Entry {
    Message(RawText<'static>),
    Completed(CommandCompleted),
}

pub(crate) struct AnswerLog {
    send: Option<flume::Sender<Entry>>,
    thread: Option<JoinHandle<()>>,
}

impl AnswerLog {
    pub(crate) fn spawn(language: Language, answers: ConsoleAnswers) -> io::Result<Self> {
        let (send, receive) = flume::unbounded::<Entry>();
        let thread = std::thread::Builder::new()
            .name("console-log".to_owned())
            .spawn(move || {
                for entry in &receive {
                    if !write(&language, &answers, entry) {
                        return;
                    }
                }
            })?;
        Ok(Self {
            send: Some(send),
            thread: Some(thread),
        })
    }

    pub(crate) fn push(&self, entry: Entry) {
        let sent = self.send.as_ref().map(|send| send.send(entry));
        if !matches!(sent, Some(Ok(()))) {
            tracing::error!("the log of the console answers stopped; an answer is lost");
        }
    }
}

impl Drop for AnswerLog {
    fn drop(&mut self) {
        self.send = None;
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::error!("the log of the console answers stopped early");
        }
    }
}

fn write(language: &Language, answers: &ConsoleAnswers, entry: Entry) -> bool {
    let answer = match entry {
        Entry::Message(message) => match message.to_text() {
            Ok(text) => {
                ConsoleAnswer::Line(mcrs_minecraft_text_flatten::plain_text(language, &text))
            }
            Err(error) => {
                tracing::error!(%error, "a console answer does not decode");
                return true;
            }
        },
        Entry::Completed(completed) => ConsoleAnswer::Completed(completed),
    };
    match (answers, answer) {
        (ConsoleAnswers::Log, ConsoleAnswer::Line(line)) => {
            tracing::info!(target: "mcrs_console", "{line}");
            true
        }
        (ConsoleAnswers::Log, ConsoleAnswer::Completed(_)) => true,
        (ConsoleAnswers::Channel(send), answer) => send.send(answer).is_ok(),
    }
}
