use std::collections::VecDeque;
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
    Line(RawText<'static>),
    Completed(CommandCompleted),
}

pub(crate) enum AnswerSink {
    Log(AnswerLog),
    Channel(AnswerChannel),
}

impl AnswerSink {
    pub(crate) fn new(language: Language, answers: ConsoleAnswers) -> io::Result<Self> {
        match answers {
            ConsoleAnswers::Log => AnswerLog::spawn(language).map(Self::Log),
            ConsoleAnswers::Channel(send) => Ok(Self::Channel(AnswerChannel {
                send,
                backlog: VecDeque::new(),
            })),
        }
    }

    pub(crate) fn push(&mut self, answer: ConsoleAnswer) {
        match self {
            Self::Log(log) => {
                if let ConsoleAnswer::Line(line) = answer {
                    log.push(line);
                }
            }
            Self::Channel(channel) => channel.backlog.push_back(answer),
        }
    }

    pub(crate) fn flush(&mut self) {
        if let Self::Channel(channel) = self {
            channel.flush();
        }
    }
}

pub(crate) struct AnswerChannel {
    send: flume::Sender<ConsoleAnswer>,
    backlog: VecDeque<ConsoleAnswer>,
}

impl AnswerChannel {
    fn flush(&mut self) {
        while let Some(answer) = self.backlog.pop_front() {
            match self.send.try_send(answer) {
                Ok(()) => {}
                Err(flume::TrySendError::Full(answer)) => {
                    self.backlog.push_front(answer);
                    return;
                }
                Err(flume::TrySendError::Disconnected(_)) => {
                    self.lose();
                    return;
                }
            }
        }
    }

    fn lose(&mut self) {
        tracing::error!(
            lost = self.backlog.len().saturating_add(1),
            "the receiver of the console answers is gone; the answers are lost"
        );
        self.backlog.clear();
    }
}

impl Drop for AnswerChannel {
    fn drop(&mut self) {
        while let Some(answer) = self.backlog.pop_front() {
            if self.send.send(answer).is_err() {
                self.lose();
                return;
            }
        }
    }
}

pub(crate) struct AnswerLog {
    send: Option<flume::Sender<RawText<'static>>>,
    thread: Option<JoinHandle<()>>,
}

impl AnswerLog {
    fn spawn(language: Language) -> io::Result<Self> {
        let (send, receive) = flume::unbounded::<RawText<'static>>();
        let thread = std::thread::Builder::new()
            .name("console-log".to_owned())
            .spawn(move || {
                for line in &receive {
                    match line.to_text() {
                        Ok(text) => tracing::info!(
                            target: "mcrs_console",
                            "{}",
                            mcrs_minecraft_text_flatten::plain_text(&language, &text)
                        ),
                        Err(error) => tracing::error!(%error, "a console answer does not decode"),
                    }
                }
            })?;
        Ok(Self {
            send: Some(send),
            thread: Some(thread),
        })
    }

    fn push(&self, line: RawText<'static>) {
        let sent = self.send.as_ref().map(|send| send.send(line));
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
