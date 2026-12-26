use std::io;
use std::mem;
use std::os::fd::OwnedFd;
use std::thread;
use std::time::Duration;

use rustix::buffer::spare_capacity;
use rustix::event::Timespec;
use rustix::event::epoll::{self, CreateFlags, Event, EventData, EventFlags};
use rustix::io::Errno;
use rustix::net::{RecvFlags, recv};

use crate::received::Pass;
use crate::slots::Slots;
use crate::wake::Wake;
use crate::{Next, ReadHalf, Received, Token};

const BYTES_PER_PASS: usize = 64 * 1024;

pub(crate) struct Epoll {
    poller: OwnedFd,
    slots: Slots<Next>,
    events: Vec<Event>,
    failed: Vec<(Token, io::ErrorKind)>,
    bytes: Box<[u8]>,
}

impl Epoll {
    pub(crate) fn new(wake: &Wake) -> io::Result<Self> {
        let poller = epoll::create(CreateFlags::CLOEXEC)?;
        epoll::add(
            &poller,
            wake,
            EventData::new_u64(Wake::EVENT),
            EventFlags::IN | EventFlags::ET,
        )?;
        Ok(Self {
            poller,
            slots: Slots::new(),
            events: Vec::new(),
            failed: Vec::new(),
            bytes: vec![0; BYTES_PER_PASS].into_boxed_slice(),
        })
    }

    pub(crate) fn len(&self) -> usize {
        self.slots.len()
    }

    pub(crate) fn add(&mut self, socket: ReadHalf) -> io::Result<Token> {
        let token = self.slots.add(socket, Next::Read)?;
        if let Some(slot) = self.slots.get_mut(token)
            && let Err(error) = watch(&self.poller, &slot.socket, token)
        {
            self.slots.remove(token);
            return Err(error.into());
        }
        Ok(token)
    }

    pub(crate) fn set(&mut self, token: Token, next: Next) -> io::Result<()> {
        let Some(slot) = self.slots.get_mut(token) else {
            return Ok(());
        };
        match (mem::replace(&mut slot.state, next), next) {
            (Next::Pause, Next::Read) => {
                if let Err(error) = watch(&self.poller, &slot.socket, token) {
                    slot.state = Next::Pause;
                    self.failed.push((token, error.kind()));
                }
            }
            (Next::Read, Next::Pause | Next::Close) => epoll::delete(&self.poller, &slot.socket)?,
            _ => {}
        }
        if next == Next::Close {
            self.slots.remove(token);
        }
        Ok(())
    }

    pub(crate) fn wait(
        &mut self,
        rest: Option<Duration>,
        limit: Option<Duration>,
    ) -> io::Result<()> {
        if let Some(rest) = rest {
            thread::sleep(rest);
        }
        let limit = if self.failed.is_empty() {
            limit
        } else {
            Some(Duration::ZERO)
        };
        let limit = limit
            .map(Timespec::try_from)
            .transpose()
            .map_err(|_| io::ErrorKind::InvalidInput)?;
        self.events.clear();
        self.events.reserve(self.slots.len() + 1);
        match epoll::wait(
            &self.poller,
            spare_capacity(&mut self.events),
            limit.as_ref(),
        ) {
            Ok(_) | Err(Errno::INTR) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    pub(crate) fn read(
        &mut self,
        mut each: impl FnMut(Token, Received<'_>) -> Next,
    ) -> io::Result<Pass> {
        let events = mem::take(&mut self.events);
        let mut pass = Pass::Empty;
        for event in &events {
            if event.data.u64() != Wake::EVENT {
                pass = Pass::Sockets;
                self.read_socket(Token::from(event.data.u64()), &mut each)?;
            }
        }
        self.events = events;
        for (token, kind) in mem::take(&mut self.failed) {
            if self.slots.get_mut(token).is_some() {
                let next = each(token, Received::Failed(kind));
                self.set(token, next)?;
            }
        }
        Ok(pass)
    }

    fn read_socket(
        &mut self,
        token: Token,
        each: &mut impl FnMut(Token, Received<'_>) -> Next,
    ) -> io::Result<()> {
        let Some(slot) = self.slots.get_mut(token) else {
            return Ok(());
        };
        let received = match recv(&slot.socket, &mut self.bytes[..], RecvFlags::DONTWAIT) {
            Ok((0, _)) => Received::End,
            Ok((read, _)) => Received::Bytes(self.bytes.get(..read).unwrap_or_default()),
            Err(Errno::AGAIN | Errno::INTR) => return Ok(()),
            Err(error) => Received::Failed(error.kind()),
        };
        let next = each(token, received);
        self.set(token, next)
    }
}

fn watch(poller: &OwnedFd, socket: &ReadHalf, token: Token) -> rustix::io::Result<()> {
    epoll::add(
        poller,
        socket,
        EventData::new_u64(token.into()),
        EventFlags::IN | EventFlags::RDHUP,
    )
}
