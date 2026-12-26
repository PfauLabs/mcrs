use std::io;
use std::os::fd::OwnedFd;
use std::thread;
use std::time::Duration;

use rustix::buffer::spare_capacity;
use rustix::event::Timespec;
use rustix::event::epoll::{self, CreateFlags, Event, EventData, EventFlags};
use rustix::io::Errno;
use rustix::net::{RecvFlags, recv};

use crate::slots::Slots;
use crate::{Next, ReadHalf, Received, Token};

const BYTES_PER_PERIOD: usize = 64 * 1024;
const NO_WAIT: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 0,
};

pub(crate) struct Epoll {
    poller: OwnedFd,
    slots: Slots<Next>,
    events: Vec<Event>,
    bytes: Box<[u8]>,
}

impl Epoll {
    pub(crate) fn new() -> io::Result<Self> {
        Ok(Self {
            poller: epoll::create(CreateFlags::CLOEXEC)?,
            slots: Slots::new(),
            events: Vec::new(),
            bytes: vec![0; BYTES_PER_PERIOD].into_boxed_slice(),
        })
    }

    pub(crate) fn len(&self) -> usize {
        self.slots.len()
    }

    pub(crate) fn add(&mut self, socket: ReadHalf) -> io::Result<Token> {
        let token = self.slots.add(socket, Next::Read)?;
        if let Some(slot) = self.slots.get_mut(token)
            && let Err(error) = epoll::add(
                &self.poller,
                &slot.socket,
                EventData::new_u64(token.into()),
                EventFlags::IN | EventFlags::RDHUP,
            )
        {
            self.slots.remove(token);
            return Err(error.into());
        }
        Ok(token)
    }

    pub(crate) fn set(&mut self, token: Token, next: Next) -> io::Result<()> {
        if next == Next::Close {
            if let Some(slot) = self.slots.remove(token) {
                epoll::delete(&self.poller, &slot.socket)?;
            }
        } else if let Some(slot) = self.slots.get_mut(token) {
            slot.state = next;
        }
        Ok(())
    }

    pub(crate) fn collect(
        &mut self,
        period: Duration,
        mut each: impl FnMut(Token, Received<'_>) -> Next,
    ) -> io::Result<()> {
        thread::sleep(period);
        let mut events = std::mem::take(&mut self.events);
        events.clear();
        events.reserve(self.slots.len().max(1));
        match epoll::wait(&self.poller, spare_capacity(&mut events), Some(&NO_WAIT)) {
            Ok(_) | Err(Errno::INTR) => {}
            Err(error) => return Err(error.into()),
        }
        for event in &events {
            self.read(Token::from(event.data.u64()), &mut each)?;
        }
        self.events = events;
        Ok(())
    }

    fn read(
        &mut self,
        token: Token,
        each: &mut impl FnMut(Token, Received<'_>) -> Next,
    ) -> io::Result<()> {
        let Some(slot) = self
            .slots
            .get_mut(token)
            .filter(|slot| slot.state == Next::Read)
        else {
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
