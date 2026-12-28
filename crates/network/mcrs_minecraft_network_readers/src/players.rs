use std::collections::VecDeque;
use std::io;
use std::mem;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Waker};
use std::time::{Duration, Instant};

use mcrs_minecraft_network::EndReason;
use mcrs_minecraft_network::packet_io::{CLOSE_TIMEOUT, Decoding, Reading, Step};
use mcrs_minecraft_protocol::frame::FrameTransform;
use mcrs_socket_recv::{Next, Received, Token};
use tokio::sync::oneshot;

use crate::connection_dropped::ConnectionDropped;

const RETRY: Duration = Duration::from_millis(5);

pub(crate) struct Players<T: FrameTransform> {
    slots: Vec<Option<Slot<T>>>,
    waiting: Vec<Token>,
    retrying: Vec<Token>,
    draining: VecDeque<(Instant, Token)>,
    scratch: Decoding<T>,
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
    ended: Option<EndReason>,
}

impl<T: FrameTransform> Players<T> {
    pub(crate) fn new() -> Self {
        Self {
            slots: Vec::new(),
            waiting: Vec::new(),
            retrying: Vec::new(),
            draining: VecDeque::new(),
            scratch: Decoding::default(),
        }
    }

    pub(crate) fn open(
        &mut self,
        token: Token,
        mut reading: Reading<T>,
        dropped: ConnectionDropped,
    ) -> Next {
        let mut connection = reading.take_connection();
        let waker = Waker::from(Arc::new(dropped));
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
                ended: None,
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

    pub(crate) fn has_open(&self) -> bool {
        self.slots
            .iter()
            .flatten()
            .any(|slot| matches!(slot.session, Session::Open(_)))
    }

    pub(crate) fn received(&mut self, token: Token, received: Received<'_>) -> Next {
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
                open.reading.receive(bytes);
                return if open.waits {
                    Next::Pause
                } else {
                    self.advance(token)
                };
            }
            Received::End => EndReason::PeerClosed,
            Received::Failed(kind) => EndReason::Io(kind),
        };
        if open.waits {
            open.ended = Some(reason);
            return Next::Pause;
        }
        self.end(token, reason)
    }

    fn end(&mut self, token: Token, reason: EndReason) -> Next {
        if let Some(Session::Open(open)) = self.remove(token) {
            open.reading.end(reason);
        }
        Next::Close
    }

    pub(crate) fn retry_waiting(
        &mut self,
        mut set: impl FnMut(Token, Next) -> io::Result<()>,
    ) -> io::Result<()> {
        mem::swap(&mut self.retrying, &mut self.waiting);
        while let Some(token) = self.retrying.pop() {
            let next = self.retry(token);
            if next != Next::Pause {
                set(token, next)?;
            }
        }
        Ok(())
    }

    fn retry(&mut self, token: Token) -> Next {
        match self.open_session(token) {
            Some(open) => open.waits = false,
            None => return Next::Pause,
        }
        self.advance(token)
    }

    fn advance(&mut self, token: Token) -> Next {
        let mut scratch = mem::take(&mut self.scratch);
        let Some(open) = self.open_session(token) else {
            self.scratch = scratch;
            return Next::Read;
        };
        let next = match open.reading.advance(&mut scratch) {
            Ok(Step::NeedsBytes) => match open.ended.take() {
                Some(reason) => self.end(token, reason),
                None => Next::Read,
            },
            Ok(Step::Held | Step::Full) => {
                open.waits = true;
                self.waiting.push(token);
                Next::Pause
            }
            Err(reason) => {
                if let Some(Session::Open(open)) = self.drain(token) {
                    open.reading.end(reason);
                }
                Next::Read
            }
        };
        self.scratch = scratch;
        next
    }

    pub(crate) fn connection_dropped(&mut self, token: Token) {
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

    pub(crate) fn time_to_next_step(&self) -> Option<Duration> {
        let expiry = self
            .draining
            .front()
            .map(|(end, _)| end.saturating_duration_since(Instant::now()));
        let retry = (!self.waiting.is_empty()).then_some(RETRY);
        expiry.into_iter().chain(retry).min()
    }

    pub(crate) fn next_expired(&mut self) -> Option<Token> {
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

    pub(crate) fn end_all(&mut self, kind: io::ErrorKind) {
        for slot in self.slots.drain(..).flatten() {
            if let Session::Open(open) = slot.session {
                open.reading.end(EndReason::Io(kind));
            }
        }
    }
}
