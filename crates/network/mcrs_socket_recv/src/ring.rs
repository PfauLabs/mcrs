use std::io;
use std::os::fd::{AsFd, AsRawFd};
use std::time::Duration;

use io_uring::types::{CancelBuilder, Fd, SubmitArgs, Timespec};
use io_uring::{IoUring, cqueue, opcode, squeue};
use rustix::io::Errno;

use crate::buffers::{Buffers, Group};
use crate::slots::Slots;
use crate::{Next, ReadHalf, Received, Token};

const SUBMISSIONS: u32 = 256;
const COMPLETIONS: u32 = 16_384;
const FLOOD_BUFFERS_PER_PERIOD: u32 = 32;
const CANCEL: u64 = u64::MAX;
const STOP_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Request {
    Idle,
    Armed(Group),
    Canceled,
}

struct Reading {
    request: Request,
    goal: Next,
    group: Group,
    taken: u32,
    period: u32,
}

pub(crate) struct Ring {
    ring: IoUring,
    buffers: Option<Buffers>,
    slots: Slots<Reading>,
    changed: Vec<Token>,
    period: u32,
}

impl Ring {
    pub(crate) fn new() -> io::Result<Self> {
        let ring = IoUring::builder()
            .setup_single_issuer()
            .setup_defer_taskrun()
            .setup_cqsize(COMPLETIONS)
            .build(SUBMISSIONS)?;
        let buffers = Buffers::new();
        if let Err(error) = buffers.register(&ring.submitter()) {
            buffers.free();
            return Err(error);
        }
        Ok(Self {
            ring,
            buffers: Some(buffers),
            slots: Slots::new(),
            changed: Vec::new(),
            period: 0,
        })
    }

    pub(crate) fn len(&self) -> usize {
        self.slots.len()
    }

    pub(crate) fn add(&mut self, socket: ReadHalf) -> io::Result<Token> {
        let reading = Reading {
            request: Request::Idle,
            goal: Next::Read,
            group: Group::Common,
            taken: 0,
            period: self.period,
        };
        let token = self.slots.add(socket, reading)?;
        self.settle(token)?;
        Ok(token)
    }

    pub(crate) fn set(&mut self, token: Token, next: Next) -> io::Result<()> {
        if let Some(slot) = self.slots.get_mut(token)
            && slot.state.goal != Next::Close
        {
            slot.state.goal = next;
            self.settle(token)?;
        }
        Ok(())
    }

    fn settle(&mut self, token: Token) -> io::Result<()> {
        let Some(slot) = self.slots.get_mut(token) else {
            return Ok(());
        };
        let entry = match (slot.state.request, slot.state.goal) {
            (Request::Idle, Next::Read) => {
                slot.state.request = Request::Armed(slot.state.group);
                let socket = Fd(slot.socket.as_fd().as_raw_fd());
                opcode::RecvMulti::new(socket, slot.state.group.id())
                    .build()
                    .user_data(token.into())
            }
            (Request::Idle, Next::Close) => {
                self.slots.remove(token);
                return Ok(());
            }
            (Request::Armed(group), goal) if goal != Next::Read || group != slot.state.group => {
                slot.state.request = Request::Canceled;
                opcode::AsyncCancel::new(token.into())
                    .build()
                    .flags(squeue::Flags::SKIP_SUCCESS)
                    .user_data(CANCEL)
            }
            (Request::Idle, Next::Pause) | (Request::Armed(_) | Request::Canceled, _) => {
                return Ok(());
            }
        };
        self.push(&entry)
    }

    fn push(&mut self, entry: &squeue::Entry) -> io::Result<()> {
        // SAFETY: the entry has no pointer. Its socket stays open, because `settle` removes a slot
        // only when the kernel has no request for it.
        while unsafe { self.ring.submission().push(entry) }.is_err() {
            self.ring.submit()?;
        }
        Ok(())
    }

    pub(crate) fn collect(
        &mut self,
        period: Duration,
        mut each: impl FnMut(Token, Received<'_>) -> Next,
    ) -> io::Result<()> {
        self.period = self.period.wrapping_add(1);
        self.wait(period)?;
        self.take_completions(&mut each);
        while let Some(token) = self.changed.pop() {
            self.settle(token)?;
        }
        Ok(())
    }

    fn wait(&mut self, period: Duration) -> io::Result<()> {
        let timeout = Timespec::from(period);
        let args = SubmitArgs::new().timespec(&timeout);
        let waited = self
            .ring
            .submitter()
            .submit_with_args(COMPLETIONS as usize, &args);
        match waited {
            Ok(_) => Ok(()),
            Err(error) => match Errno::from_io_error(&error) {
                Some(Errno::TIME | Errno::INTR | Errno::BUSY) => Ok(()),
                _ => Err(error),
            },
        }
    }

    fn take_completions(&mut self, each: &mut impl FnMut(Token, Received<'_>) -> Next) {
        let Self {
            ring,
            buffers,
            slots,
            changed,
            period,
        } = self;
        let Some(buffers) = buffers else {
            return;
        };
        for completion in ring.completion() {
            let buffer = cqueue::buffer_select(completion.flags());
            let token = Token::from(completion.user_data());
            if completion.user_data() != CANCEL
                && let Some(slot) = slots.get_mut(token)
            {
                let state = &mut slot.state;
                if !cqueue::more(completion.flags()) {
                    state.request = Request::Idle;
                    changed.push(token);
                }
                let received = received(completion.result(), buffer, buffers);
                if let Some(received) = received
                    && state.goal != Next::Close
                {
                    state.goal = each(token, received);
                    if state.starts_flood(*period) || state.goal != Next::Read {
                        changed.push(token);
                    }
                }
            }
            if let Some(id) = buffer {
                buffers.give(id);
            }
        }
        buffers.publish();
    }
}

fn received(result: i32, buffer: Option<u16>, buffers: &Buffers) -> Option<Received<'_>> {
    match (usize::try_from(result), buffer) {
        (Ok(0), _) => Some(Received::End),
        (Ok(len), Some(id)) => Some(Received::Bytes(buffers.bytes(id, len))),
        (Ok(_), None) => None,
        (Err(_), _) => match Errno::from_raw_os_error(result.saturating_neg()) {
            Errno::NOBUFS | Errno::CANCELED | Errno::INTR | Errno::AGAIN => None,
            error => Some(Received::Failed(error.kind())),
        },
    }
}

impl Reading {
    fn starts_flood(&mut self, period: u32) -> bool {
        if self.period != period {
            self.period = period;
            self.taken = 0;
        }
        self.taken = self.taken.saturating_add(1);
        let starts = self.group == Group::Common && self.taken > FLOOD_BUFFERS_PER_PERIOD;
        if starts {
            self.group = Group::Flood;
        }
        starts
    }
}

impl Drop for Ring {
    fn drop(&mut self) {
        let canceled = self.ring.submitter().register_sync_cancel(
            Some(Timespec::from(STOP_TIMEOUT)),
            CancelBuilder::any().all(),
        );
        let stopped = match canceled {
            Ok(()) => true,
            Err(error) => error.kind() == io::ErrorKind::NotFound,
        };
        if stopped && let Some(buffers) = self.buffers.take() {
            buffers.free();
        }
    }
}
