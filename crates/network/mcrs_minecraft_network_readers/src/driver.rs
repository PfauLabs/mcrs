use std::io;

use mcrs_minecraft_network::EndReason;
use mcrs_minecraft_network::packet_io::Reading;
use mcrs_minecraft_protocol::frame::FrameTransform;
use mcrs_socket_recv::{Next, ReadHalf, Receiver, Token};
use tokio::sync::mpsc::error::TryRecvError;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tracing::error;

use crate::connection_dropped::ConnectionDropped;
use crate::players::Players;

pub(crate) struct Admission<T: FrameTransform> {
    pub(crate) socket: ReadHalf,
    pub(crate) reading: Reading<T>,
}

pub(crate) struct Driver<T: FrameTransform> {
    receiver: Receiver,
    admitted: UnboundedReceiver<Admission<T>>,
    dropped_sender: UnboundedSender<Token>,
    dropped: UnboundedReceiver<Token>,
    players: Players<T>,
}

impl<T: FrameTransform> Driver<T> {
    pub(crate) fn new(receiver: Receiver, admitted: UnboundedReceiver<Admission<T>>) -> Self {
        let (dropped_sender, dropped) = unbounded_channel();
        Self {
            receiver,
            admitted,
            dropped_sender,
            dropped,
            players: Players::new(),
        }
    }

    pub(crate) fn run(mut self) {
        if let Err(error) = self.read_until_unused() {
            error!("the socket reader stopped, so its players leave: {error}");
            self.players.end_all(error.kind());
        }
    }

    fn read_until_unused(&mut self) -> io::Result<()> {
        loop {
            while let Ok(token) = self.dropped.try_recv() {
                self.players.connection_dropped(token);
                self.receiver.set(token, Next::Read)?;
            }
            if !self.admit()? {
                return Ok(());
            }
            while let Some(token) = self.players.next_expired() {
                self.receiver.set(token, Next::Close)?;
            }
            let Self {
                receiver, players, ..
            } = self;
            players.retry_waiting(|token, next| receiver.set(token, next))?;
            let limit = players.time_to_next_step();
            receiver.collect(limit, |token, received| players.received(token, received))?;
        }
    }

    fn admit(&mut self) -> io::Result<bool> {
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
                reading.end(EndReason::Io(error.kind()));
                return Ok(());
            }
        };
        let connection_dropped = ConnectionDropped {
            token,
            dropped: self.dropped_sender.clone(),
            reader: self.receiver.wake(),
        };
        let next = self.players.open(token, reading, connection_dropped);
        self.receiver.set(token, next)
    }
}
