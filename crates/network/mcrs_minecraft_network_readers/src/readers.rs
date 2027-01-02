use std::io;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use mcrs_minecraft_network::packet_io::{ByteStream, PacketIo, Reading};
use mcrs_minecraft_network::{ConnectionPackets, EndReason, Framing, Inbound, Peer, RawConnection};
use mcrs_minecraft_protocol::EndpointProfile;
use mcrs_minecraft_protocol::frame::FrameTransform;
use mcrs_socket_recv::{Backend, ReadHalf, Receiver, Wake};
use tokio::sync::mpsc::error::SendError;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tracing::info;

use crate::driver::{Admission, Driver};
use crate::read_mode::ReadMode;
use crate::reader_start_error::ReaderStartError;

const GAP: Duration = Duration::from_millis(1);

#[derive(Clone)]
pub struct Readers<T: FrameTransform>(Option<Admissions<T>>);

#[derive(Clone)]
struct Admissions<T: FrameTransform> {
    queue: UnboundedSender<Admission<T>>,
    reader: Wake,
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
                    info!("network read mode: {backend}");
                    return Ok(Self(Some(admissions)));
                }
                Err(source) if mode == ReadMode::Auto => {
                    info!("network read mode {backend} is not available: {source}");
                }
                Err(source) => return Err(ReaderStartError { backend, source }),
            }
        }
        info!("network read mode: tokio");
        Ok(Self(None))
    }

    pub fn connect<S: ByteStream>(
        &self,
        io: PacketIo<S>,
        peer: Peer,
        profile: &'static EndpointProfile,
        transform: T,
        own: ConnectionPackets,
        framing: Framing<T>,
    ) -> io::Result<RawConnection<T>> {
        let inbound = Inbound::FromClient;
        let own = Some(own);
        let Some(admissions) = &self.0 else {
            return Ok(io.into_raw_connection(peer, profile, inbound, transform, own, framing));
        };
        let (stream, io) = io.replace_stream(());
        match stream.into_tcp() {
            Ok(stream) => {
                let (socket, writer) = mcrs_socket_recv::split(stream)?;
                let (_, io) = io.replace_stream(writer);
                let (connection, reading) = io
                    .into_parts(peer, profile, inbound, transform, own, framing)
                    .start_writer();
                admissions.admit(socket, reading);
                Ok(connection)
            }
            Err(stream) => {
                let (_, io) = io.replace_stream(stream);
                Ok(io.into_raw_connection(peer, profile, inbound, transform, own, framing))
            }
        }
    }
}

impl<T: FrameTransform + Send> Admissions<T> {
    fn start(backend: Backend) -> io::Result<Self> {
        let (queue, admitted) = unbounded_channel();
        let (opened_sender, opened) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("socket reader".to_owned())
            .spawn(move || {
                let (opened, receiver) = match Receiver::open(backend, GAP) {
                    Ok(receiver) => (Ok(receiver.wake()), Some(receiver)),
                    Err(error) => (Err(error), None),
                };
                if opened_sender.send(opened).is_ok()
                    && let Some(receiver) = receiver
                {
                    Driver::new(receiver, admitted).run();
                }
            })?;
        let reader = opened
            .recv()
            .unwrap_or_else(|_| Err(io::ErrorKind::BrokenPipe.into()))?;
        Ok(Self { queue, reader })
    }

    fn admit(&self, socket: ReadHalf, reading: Reading<T>) {
        if let Err(SendError(admission)) = self.queue.send(Admission { socket, reading }) {
            admission.reading.end(EndReason::Internal);
        }
        self.reader.wake();
    }
}
