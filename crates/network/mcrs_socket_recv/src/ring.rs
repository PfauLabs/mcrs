use std::io;
use std::os::fd::{AsFd, AsRawFd};
use std::time::Duration;

use io_uring::types::{CancelBuilder, Fd, SubmitArgs, Timespec};
use io_uring::{IoUring, cqueue, opcode, squeue};
use rustix::io::Errno;

use crate::buffers::Buffers;
use crate::slots::Slots;
use crate::{Next, ReadHalf, Received, Token};

const SUBMISSIONS: u32 = 256;
const COMPLETIONS: u32 = 16_384;
const BYTES_PER_PERIOD: usize = 64 * 1024;
const CANCEL: u64 = u64::MAX;
const STOP_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Request {
    Idle,
    Armed,
    Canceled,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Goal {
    Read,
    Rest,
    Pause,
    Close,
}

struct Reading {
    request: Request,
    goal: Goal,
    taken: usize,
    period: u32,
}

pub(crate) struct Ring {
    ring: IoUring,
    buffers: Option<Buffers>,
    slots: Slots<Reading>,
    resting: Vec<Token>,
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
            resting: Vec::new(),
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
            goal: Goal::Read,
            taken: 0,
            period: self.period,
        };
        let token = self.slots.add(socket, reading)?;
        self.settle(token)?;
        Ok(token)
    }

    pub(crate) fn set(&mut self, token: Token, next: Next) -> io::Result<()> {
        let goal = match next {
            Next::Read => Goal::Read,
            Next::Pause => Goal::Pause,
            Next::Close => Goal::Close,
        };
        self.aim(token, goal)
    }

    fn aim(&mut self, token: Token, goal: Goal) -> io::Result<()> {
        if let Some(slot) = self.slots.get_mut(token)
            && slot.state.goal != Goal::Close
        {
            slot.state.goal = goal;
            self.settle(token)?;
        }
        Ok(())
    }

    fn settle(&mut self, token: Token) -> io::Result<()> {
        let Some(slot) = self.slots.get_mut(token) else {
            return Ok(());
        };
        let entry = match (slot.state.request, slot.state.goal) {
            (Request::Idle, Goal::Read) => {
                slot.state.request = Request::Armed;
                let socket = Fd(slot.socket.as_fd().as_raw_fd());
                opcode::RecvMulti::new(socket, Buffers::GROUP)
                    .build()
                    .user_data(token.into())
            }
            (Request::Idle, Goal::Close) => {
                self.slots.remove(token);
                return Ok(());
            }
            (Request::Armed, Goal::Rest | Goal::Pause | Goal::Close) => {
                slot.state.request = Request::Canceled;
                opcode::AsyncCancel::new(token.into())
                    .build()
                    .flags(squeue::Flags::SKIP_SUCCESS)
                    .user_data(CANCEL)
            }
            (Request::Idle, Goal::Rest | Goal::Pause)
            | (Request::Armed, Goal::Read)
            | (Request::Canceled, _) => return Ok(()),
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
        while let Some(token) = self.resting.pop() {
            if let Some(slot) = self.slots.get_mut(token)
                && slot.state.goal == Goal::Rest
            {
                self.aim(token, Goal::Read)?;
            }
        }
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
            resting,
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
                    && state.goal != Goal::Close
                {
                    state.take(received, *period, each(token, received));
                    if state.goal == Goal::Rest {
                        resting.push(token);
                    }
                    if state.goal != Goal::Read {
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
    fn take(&mut self, received: Received<'_>, period: u32, next: Next) {
        let bytes = match received {
            Received::Bytes(bytes) => bytes.len(),
            Received::End | Received::Failed(_) => 0,
        };
        if self.period != period {
            self.period = period;
            self.taken = 0;
        }
        self.taken = self.taken.saturating_add(bytes);
        self.goal = match next {
            Next::Pause => Goal::Pause,
            Next::Close => Goal::Close,
            Next::Read if self.taken > BYTES_PER_PERIOD => Goal::Rest,
            Next::Read => Goal::Read,
        };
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
