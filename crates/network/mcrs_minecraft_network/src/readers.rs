use std::collections::VecDeque;
use std::io;
use std::mem;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Wake, Waker};
use std::thread;
use std::time::{Duration, Instant};

use flume::TryRecvError;
use mcrs_minecraft_protocol::frame::FrameTransform;
use mcrs_socket_recv::{Backend, Next, ReadHalf, Received, Receiver, Token};
use thiserror::Error;
use tokio::sync::oneshot;
use tracing::{error, info};

use crate::EndReason;
use crate::packet_io::{CLOSE_TIMEOUT, Decoding, Reading, Step, report_end};

const PERIOD: Duration = Duration::from_millis(5);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReadMode {
    #[default]
    Auto,
    IoUring,
    Epoll,
    Tokio,
}

#[derive(Debug, Error)]
#[error("the {backend} reader cannot run: {source}")]
pub struct ReaderStartError {
    pub backend: Backend,
    pub source: io::Error,
}

#[derive(Clone)]
pub struct Readers<T: FrameTransform>(Option<Admissions<T>>);

#[derive(Clone)]
pub(crate) struct Admissions<T: FrameTransform>(flume::Sender<Admission<T>>);

struct Admission<T: FrameTransform> {
    socket: ReadHalf,
    reading: Reading<T>,
}

impl<T: FrameTransform + Send> Readers<T> {
    pub fn start(mode: ReadMode) -> Result<Self, ReaderStartError> {
        let backends: &[Backend] = match mode {
            ReadMode::Auto => &[Backend::IoUring, Backend::Epoll],
            ReadMode::IoUring => &[Backend::IoUring],
            ReadMode::Epoll => &[Backend::Epoll],
            ReadMode::Tokio => &[],
        };
        for &backend in backends {
            match Admissions::start(backend) {
                Ok(admissions) => {
                    info!("{backend} reads the sockets of the players");
                    return Ok(Self(Some(admissions)));
                }
                Err(source) if mode == ReadMode::Auto => {
                    info!("{backend} cannot read the sockets of the players: {source}");
                }
                Err(source) => return Err(ReaderStartError { backend, source }),
            }
        }
        info!("tokio reads the sockets of the players");
        Ok(Self(None))
    }

    pub(crate) fn admissions(&self) -> Option<&Admissions<T>> {
        self.0.as_ref()
    }
}

impl<T: FrameTransform + Send> Admissions<T> {
    fn start(backend: Backend) -> io::Result<Self> {
        let (admissions, admitted) = flume::unbounded();
        let (opened_sender, opened) = flume::bounded(1);
        thread::Builder::new()
            .name("socket reader".to_owned())
            .spawn(move || {
                let (opened, receiver) = match Receiver::open(backend) {
                    Ok(receiver) => (Ok(()), Some(receiver)),
                    Err(error) => (Err(error), None),
                };
                if opened_sender.send(opened).is_ok()
                    && let Some(receiver) = receiver
                {
                    Driver::new(receiver, admitted).run();
                }
            })?;
        opened
            .recv()
            .unwrap_or_else(|_| Err(io::ErrorKind::BrokenPipe.into()))?;
        Ok(Self(admissions))
    }

    pub(crate) fn admit(&self, socket: ReadHalf, reading: Reading<T>) {
        if let Err(flume::SendError(admission)) = self.0.send(Admission { socket, reading }) {
            report_end(admission.reading.end, EndReason::Internal);
        }
    }
}

struct ConnectionDropped {
    token: Token,
    dropped: flume::Sender<Token>,
}

impl Wake for ConnectionDropped {
    fn wake(self: Arc<Self>) {
        let _ = self.dropped.send(self.token);
    }
}

struct Driver<T: FrameTransform> {
    receiver: Receiver,
    admitted: flume::Receiver<Admission<T>>,
    dropped_sender: flume::Sender<Token>,
    dropped: flume::Receiver<Token>,
    players: Players<T>,
    retrying: Vec<Token>,
}

impl<T: FrameTransform> Driver<T> {
    fn new(receiver: Receiver, admitted: flume::Receiver<Admission<T>>) -> Self {
        let (dropped_sender, dropped) = flume::unbounded();
        Self {
            receiver,
            admitted,
            dropped_sender,
            dropped,
            players: Players {
                slots: Vec::new(),
                waiting: Vec::new(),
                draining: VecDeque::new(),
                spare: None,
            },
            retrying: Vec::new(),
        }
    }

    fn run(mut self) {
        if let Err(error) = self.read_until_unused() {
            error!("the socket reader stopped, so its players leave: {error}");
            self.players.end_all(error.kind());
        }
    }

    fn read_until_unused(&mut self) -> io::Result<()> {
        while self.admit()? {
            while let Ok(token) = self.dropped.try_recv() {
                self.players.connection_dropped(token);
                self.receiver.set(token, Next::Read)?;
            }
            while let Some(token) = self.players.next_expired() {
                self.receiver.set(token, Next::Close)?;
            }
            self.retry_waiting()?;
            let Self {
                receiver, players, ..
            } = self;
            receiver.collect(PERIOD, |token, received| players.received(token, received))?;
        }
        Ok(())
    }

    fn admit(&mut self) -> io::Result<bool> {
        if self.receiver.is_empty() {
            let Ok(admission) = self.admitted.recv() else {
                return Ok(false);
            };
            self.add(admission)?;
        }
        loop {
            match self.admitted.try_recv() {
                Ok(admission) => self.add(admission)?,
                Err(TryRecvError::Empty) => return Ok(true),
                Err(TryRecvError::Disconnected) => return Ok(self.players.has_open()),
            }
        }
    }

    fn add(&mut self, admission: Admission<T>) -> io::Result<()> {
        let Admission { socket, reading } = admission;
        let token = match self.receiver.add(socket) {
            Ok(token) => token,
            Err(error) => {
                report_end(reading.end, EndReason::Io(error.kind()));
                return Ok(());
            }
        };
        let dropped = self.dropped_sender.clone();
        let next = self.players.open(token, reading, dropped);
        self.receiver.set(token, next)
    }

    fn retry_waiting(&mut self) -> io::Result<()> {
        mem::swap(&mut self.retrying, &mut self.players.waiting);
        while let Some(token) = self.retrying.pop() {
            let next = self.players.retry(token);
            if next != Next::Pause {
                self.receiver.set(token, next)?;
            }
        }
        Ok(())
    }
}

struct Players<T: FrameTransform> {
    slots: Vec<Option<Slot<T>>>,
    waiting: Vec<Token>,
    draining: VecDeque<(Instant, Token)>,
    spare: Option<Box<Decoding<T>>>,
}

struct Slot<T: FrameTransform> {
    token: Token,
    session: Session<T>,
}

enum Session<T: FrameTransform> {
    Open(Box<Open<T>>),
    Draining,
}

struct Open<T: FrameTransform> {
    reading: Reading<T>,
    _connection: Option<oneshot::Receiver<()>>,
    waits: bool,
}

impl<T: FrameTransform> Players<T> {
    fn open(
        &mut self,
        token: Token,
        mut reading: Reading<T>,
        dropped: flume::Sender<Token>,
    ) -> Next {
        let mut connection = reading.sender.take_receiver();
        let waker = Waker::from(Arc::new(ConnectionDropped { token, dropped }));
        if let Some(connection) = &mut connection
            && Pin::new(connection)
                .poll(&mut Context::from_waker(&waker))
                .is_ready()
        {
            waker.wake();
        }
        let slot = Slot {
            token,
            session: Session::Open(Box::new(Open {
                reading,
                _connection: connection,
                waits: false,
            })),
        };
        if self.slots.len() <= token.index() {
            self.slots.resize_with(token.index() + 1, || None);
        }
        if let Some(entry) = self.slots.get_mut(token.index()) {
            *entry = Some(slot);
        }
        self.advance(token)
    }

    fn slot(&mut self, token: Token) -> Option<&mut Slot<T>> {
        self.slots
            .get_mut(token.index())?
            .as_mut()
            .filter(|slot| slot.token == token)
    }

    fn open_session(&mut self, token: Token) -> Option<&mut Open<T>> {
        match &mut self.slot(token)?.session {
            Session::Open(open) => Some(open),
            Session::Draining => None,
        }
    }

    fn has_open(&self) -> bool {
        self.slots
            .iter()
            .flatten()
            .any(|slot| matches!(slot.session, Session::Open(_)))
    }

    fn received(&mut self, token: Token, received: Received<'_>) -> Next {
        let Some(open) = self.open_session(token) else {
            return match received {
                Received::Bytes(_) => Next::Read,
                Received::End | Received::Failed(_) => {
                    self.remove(token);
                    Next::Close
                }
            };
        };
        let reason = match received {
            Received::Bytes(bytes) => {
                open.reading.frames.receive(bytes);
                return if open.waits {
                    Next::Pause
                } else {
                    self.advance(token)
                };
            }
            Received::End | Received::Failed(_) if open.waits => return Next::Pause,
            Received::End => EndReason::PeerClosed,
            Received::Failed(kind) => EndReason::Io(kind),
        };
        if let Some(Session::Open(open)) = self.remove(token) {
            report_end(open.reading.end, reason);
        }
        Next::Close
    }

    fn retry(&mut self, token: Token) -> Next {
        match self.open_session(token) {
            Some(open) => open.waits = false,
            None => return Next::Pause,
        }
        self.advance(token)
    }

    fn advance(&mut self, token: Token) -> Next {
        let mut spare = self.spare.take();
        let Some(open) = self.open_session(token) else {
            return Next::Read;
        };
        let Reading { frames, sender, .. } = &mut open.reading;
        let step = frames.advance(sender, &mut spare);
        let next = match step {
            Ok(Step::NeedsBytes) => Next::Read,
            Ok(Step::Held | Step::Full) => {
                open.waits = true;
                self.waiting.push(token);
                Next::Pause
            }
            Err(reason) => {
                if let Some(Session::Open(open)) = self.drain(token) {
                    report_end(open.reading.end, reason);
                }
                Next::Read
            }
        };
        self.spare = spare;
        next
    }

    fn connection_dropped(&mut self, token: Token) {
        if self.open_session(token).is_some() {
            self.drain(token);
        }
    }

    fn drain(&mut self, token: Token) -> Option<Session<T>> {
        let slot = self.slot(token)?;
        let session = mem::replace(&mut slot.session, Session::Draining);
        self.draining
            .push_back((Instant::now() + CLOSE_TIMEOUT, token));
        Some(session)
    }

    fn next_expired(&mut self) -> Option<Token> {
        let now = Instant::now();
        while let Some((_, token)) = self.draining.pop_front_if(|(end, _)| *end <= now) {
            if self.remove(token).is_some() {
                return Some(token);
            }
        }
        None
    }

    fn remove(&mut self, token: Token) -> Option<Session<T>> {
        self.slots
            .get_mut(token.index())?
            .take_if(|slot| slot.token == token)
            .map(|slot| slot.session)
    }

    fn end_all(&mut self, kind: io::ErrorKind) {
        for slot in self.slots.drain(..).flatten() {
            if let Session::Open(open) = slot.session {
                report_end(open.reading.end, EndReason::Io(kind));
            }
        }
    }
}
