use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::time::Duration;

use rustix::net::{SendFlags, send};

use crate::epoll::Epoll;
use crate::ring::Ring;
use crate::{Backend, Next, ReadHalf, Received, Token};

pub struct Receiver(Kind);

enum Kind {
    Epoll(Epoll),
    Ring(Box<Ring>),
}

const TEST_PERIOD: Duration = Duration::from_millis(1);
const TEST_PERIODS: usize = 100;
const TEST_BYTES: &[u8] = b"test";

impl Receiver {
    pub fn open(backend: Backend) -> io::Result<Self> {
        let mut receiver = Self(match backend {
            Backend::Epoll => Kind::Epoll(Epoll::new()?),
            Backend::IoUring => Kind::Ring(Box::new(Ring::new()?)),
        });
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
                receiver.collect(TEST_PERIOD, |_, received| {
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
            receiver.collect(TEST_PERIOD, |_, _| Next::Read)?;
            Ok(receiver.is_empty())
        })
    }

    fn repeat(&mut self, mut step: impl FnMut(&mut Self) -> io::Result<bool>) -> io::Result<()> {
        for _ in 0..TEST_PERIODS {
            if step(self)? {
                return Ok(());
            }
        }
        Err(io::ErrorKind::TimedOut.into())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        match &self.0 {
            Kind::Epoll(epoll) => epoll.len() == 0,
            Kind::Ring(ring) => ring.len() == 0,
        }
    }

    pub fn add(&mut self, socket: ReadHalf) -> io::Result<Token> {
        match &mut self.0 {
            Kind::Epoll(epoll) => epoll.add(socket),
            Kind::Ring(ring) => ring.add(socket),
        }
    }

    pub fn set(&mut self, token: Token, next: Next) -> io::Result<()> {
        match &mut self.0 {
            Kind::Epoll(epoll) => epoll.set(token, next),
            Kind::Ring(ring) => ring.set(token, next),
        }
    }

    pub fn collect(
        &mut self,
        period: Duration,
        each: impl FnMut(Token, Received<'_>) -> Next,
    ) -> io::Result<()> {
        match &mut self.0 {
            Kind::Epoll(epoll) => epoll.collect(period, each),
            Kind::Ring(ring) => ring.collect(period, each),
        }
    }
}
