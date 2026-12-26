use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use rustix::net::{SendFlags, send};

use crate::epoll::Epoll;
use crate::ring::Ring;
use crate::wake::Wake;
use crate::{Backend, Next, ReadHalf, Received, Token};

pub struct Receiver {
    kind: Kind,
    wake: Wake,
    gap: Duration,
    last_read: Option<Instant>,
}

enum Kind {
    Epoll(Epoll),
    Ring(Box<Ring>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pass {
    Empty,
    Sockets,
}

const TEST_LIMIT: Duration = Duration::from_millis(1);
const TEST_STEPS: usize = 100;
const TEST_BYTES: &[u8] = b"test";

impl Receiver {
    pub fn open(backend: Backend, gap: Duration) -> io::Result<Self> {
        let wake = Wake::new()?;
        let mut receiver = Self {
            kind: match backend {
                Backend::Epoll => Kind::Epoll(Epoll::new(&wake)?),
                Backend::IoUring => Kind::Ring(Box::new(Ring::new(wake.clone())?)),
            },
            wake,
            gap,
            last_read: None,
        };
        receiver.test()?;
        Ok(receiver)
    }

    fn test(&mut self) -> io::Result<()> {
        let (local, peer) = UnixStream::pair()?;
        let token = self.add(OwnedFd::from(local).into())?;
        for _ in 0..2 {
            send(&peer, TEST_BYTES, SendFlags::NOSIGNAL)?;
            let mut read = 0;
            self.repeat(|receiver| {
                receiver.collect(Some(TEST_LIMIT), |_, received| {
                    if let Received::Bytes(bytes) = received {
                        read += bytes.len();
                    }
                    Next::Pause
                })?;
                Ok(read == TEST_BYTES.len())
            })?;
            self.set(token, Next::Read)?;
        }
        self.set(token, Next::Close)?;
        self.repeat(|receiver| {
            receiver.collect(Some(TEST_LIMIT), |_, _| Next::Read)?;
            Ok(receiver.is_empty())
        })
    }

    fn repeat(&mut self, mut step: impl FnMut(&mut Self) -> io::Result<bool>) -> io::Result<()> {
        for _ in 0..TEST_STEPS {
            if step(self)? {
                return Ok(());
            }
        }
        Err(io::ErrorKind::TimedOut.into())
    }

    #[must_use]
    pub fn wake(&self) -> Wake {
        self.wake.clone()
    }

    fn is_empty(&self) -> bool {
        match &self.kind {
            Kind::Epoll(epoll) => epoll.len() == 0,
            Kind::Ring(ring) => ring.len() == 0,
        }
    }

    pub fn add(&mut self, socket: ReadHalf) -> io::Result<Token> {
        match &mut self.kind {
            Kind::Epoll(epoll) => epoll.add(socket),
            Kind::Ring(ring) => ring.add(socket),
        }
    }

    pub fn set(&mut self, token: Token, next: Next) -> io::Result<()> {
        match &mut self.kind {
            Kind::Epoll(epoll) => epoll.set(token, next),
            Kind::Ring(ring) => ring.set(token, next),
        }
    }

    pub fn collect(
        &mut self,
        limit: Option<Duration>,
        each: impl FnMut(Token, Received<'_>) -> Next,
    ) -> io::Result<()> {
        let rest = self
            .last_read
            .map(|last| self.gap.saturating_sub(last.elapsed()))
            .filter(|rest| !rest.is_zero());
        match &mut self.kind {
            Kind::Epoll(epoll) => epoll.wait(rest, limit)?,
            Kind::Ring(ring) => ring.wait(rest, limit)?,
        }
        let now = Instant::now();
        let pass = match &mut self.kind {
            Kind::Epoll(epoll) => epoll.read(each)?,
            Kind::Ring(ring) => ring.read(each)?,
        };
        if pass == Pass::Sockets {
            self.last_read = Some(now);
        }
        Ok(())
    }
}
