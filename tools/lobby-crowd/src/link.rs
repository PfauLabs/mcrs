use std::collections::VecDeque;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Context, Poll, ready};
use std::time::{Duration, Instant};

use bytes::{Buf, Bytes};
use mcrs_minecraft_network::packet_io::ByteStream;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpSocket;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::time::Sleep;

use crate::schedule::{Dice, time};
use mcrs_minecraft_lobby_scenario::LinkShape;

const READ_CHUNK: usize = 16 * 1024;
const MOST_IN_FLIGHT: usize = 512 * 1024;
const TIMER_GRAIN: Duration = Duration::from_millis(1);

#[derive(Default)]
pub(crate) struct WireBytes {
    pub received: AtomicU64,
    pub sent: AtomicU64,
}

struct Pipe {
    started: Instant,
    free_at_nanos: AtomicU64,
    nanos_per_byte: f64,
}

impl Pipe {
    fn new(mbit: f64) -> Self {
        Self {
            started: Instant::now(),
            free_at_nanos: AtomicU64::new(0),
            nanos_per_byte: 8e3 / mbit,
        }
    }

    fn reserve(&self, bytes: usize, now: Instant) -> Instant {
        let cost = (bytes as f64 * self.nanos_per_byte) as u64;
        let now = now.saturating_duration_since(self.started).as_nanos() as u64;
        let taken = |free_at: u64| free_at.max(now) + cost;
        let before = self
            .free_at_nanos
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |free_at| {
                Some(taken(free_at))
            })
            .unwrap_or(now);
        self.started + Duration::from_nanos(taken(before))
    }
}

pub(crate) struct Link {
    shape: LinkShape,
    shared: Option<Pipe>,
    pub(crate) wire: WireBytes,
}

impl Link {
    pub fn new(shape: LinkShape) -> Self {
        Self {
            shape,
            shared: shape.total_mbit.map(Pipe::new),
            wire: WireBytes::default(),
        }
    }

    fn is_shaped(&self) -> bool {
        self.shared.is_some()
            || self.shape.client_mbit.is_some()
            || self.shape.round_trip_ms > 0.0
            || self.shape.jitter_ms > 0.0
    }

    pub(crate) async fn connect(
        self: &Arc<Self>,
        address: SocketAddr,
        dice: Dice,
    ) -> io::Result<ShapedStream> {
        let socket = if address.is_ipv4() {
            TcpSocket::new_v4()?
        } else {
            TcpSocket::new_v6()?
        };
        socket.set_recv_buffer_size(self.shape.receive_buffer_bytes)?;
        let stream = socket.connect(address).await?;
        stream.set_nodelay(true)?;
        tokio::time::sleep(time(self.shape.round_trip_ms / 1e3)).await;
        let (read, write) = stream.into_split();
        Ok(ShapedStream {
            read: ShapedRead {
                inner: read,
                link: Arc::clone(self),
                own: self.shape.client_mbit.map(Pipe::new),
                dice,
                in_flight: VecDeque::new(),
                in_flight_bytes: 0,
                last_arrival: Instant::now(),
                free_at: Instant::now(),
                timer: Box::pin(tokio::time::sleep(Duration::ZERO)),
                ended: false,
            },
            write: CountedWrite {
                inner: write,
                link: Arc::clone(self),
            },
        })
    }
}

pub(crate) struct ShapedStream {
    read: ShapedRead,
    write: CountedWrite,
}

pub(crate) struct ShapedRead {
    inner: OwnedReadHalf,
    link: Arc<Link>,
    own: Option<Pipe>,
    dice: Dice,
    in_flight: VecDeque<(Instant, Bytes)>,
    in_flight_bytes: usize,
    last_arrival: Instant,
    free_at: Instant,
    timer: Pin<Box<Sleep>>,
    ended: bool,
}

impl ShapedRead {
    fn accept(&mut self, chunk: &[u8], now: Instant) {
        let pipes = [self.link.shared.as_ref(), self.own.as_ref()];
        let through = pipes
            .into_iter()
            .flatten()
            .map(|pipe| pipe.reserve(chunk.len(), now))
            .max()
            .unwrap_or(now);
        self.free_at = through;
        let shape = self.link.shape;
        let delay = shape.round_trip_ms + shape.jitter_ms * self.dice.unit();
        self.last_arrival = self.last_arrival.max(through + time(delay / 1e3));
        self.in_flight_bytes += chunk.len();
        self.in_flight
            .push_back((self.last_arrival, Bytes::copy_from_slice(chunk)));
    }

    fn may_read(&self, now: Instant) -> bool {
        !self.ended && self.in_flight_bytes < MOST_IN_FLIGHT && self.free_at <= now + TIMER_GRAIN
    }

    fn fill(&mut self, context: &mut Context<'_>) -> io::Result<()> {
        let mut scratch = [0u8; READ_CHUNK];
        loop {
            let now = Instant::now();
            if !self.may_read(now) {
                return Ok(());
            }
            let mut chunk = ReadBuf::new(&mut scratch);
            match Pin::new(&mut self.inner).poll_read(context, &mut chunk) {
                Poll::Pending => return Ok(()),
                Poll::Ready(Err(error)) => return Err(error),
                Poll::Ready(Ok(())) if chunk.filled().is_empty() => self.ended = true,
                Poll::Ready(Ok(())) => {
                    let read = chunk.filled().len() as u64;
                    self.link.wire.received.fetch_add(read, Ordering::Relaxed);
                    self.accept(chunk.filled(), now);
                }
            }
        }
    }

    fn deliver(&mut self, out: &mut ReadBuf<'_>) -> bool {
        let now = Instant::now();
        let before = out.filled().len();
        while out.remaining() > 0
            && let Some((arrival, chunk)) = self.in_flight.front_mut()
            && *arrival <= now + TIMER_GRAIN
        {
            let count = chunk.len().min(out.remaining());
            out.put_slice(chunk.get(..count).unwrap_or_default());
            chunk.advance(count);
            self.in_flight_bytes -= count;
            if chunk.is_empty() {
                self.in_flight.pop_front();
            }
        }
        out.filled().len() > before
    }

    fn next_event(&self) -> Option<Instant> {
        let arrival = self.in_flight.front().map(|(arrival, _)| *arrival);
        let now = Instant::now();
        let window_open = !self.ended && self.in_flight_bytes < MOST_IN_FLIGHT;
        let free = (window_open && self.free_at > now + TIMER_GRAIN).then_some(self.free_at);
        arrival.into_iter().chain(free).min()
    }
}

impl AsyncRead for ShapedRead {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        out: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = &mut *self;
        if !this.link.is_shaped() {
            let before = out.filled().len();
            ready!(Pin::new(&mut this.inner).poll_read(context, out))?;
            let read = (out.filled().len() - before) as u64;
            this.link.wire.received.fetch_add(read, Ordering::Relaxed);
            return Poll::Ready(Ok(()));
        }
        loop {
            this.fill(context)?;
            if this.deliver(out) || (this.ended && this.in_flight.is_empty()) {
                return Poll::Ready(Ok(()));
            }
            let Some(at) = this.next_event() else {
                return Poll::Pending;
            };
            this.timer.as_mut().reset(at.into());
            ready!(this.timer.as_mut().poll(context));
        }
    }
}

pub(crate) struct CountedWrite {
    inner: OwnedWriteHalf,
    link: Arc<Link>,
}

impl AsyncWrite for CountedWrite {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let written = ready!(Pin::new(&mut self.inner).poll_write(context, bytes))?;
        self.link
            .wire
            .sent
            .fetch_add(written as u64, Ordering::Relaxed);
        Poll::Ready(Ok(written))
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(context)
    }
}

impl AsyncRead for ShapedStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        out: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.read).poll_read(context, out)
    }
}

impl AsyncWrite for ShapedStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.write).poll_write(context, bytes)
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.write).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.write).poll_shutdown(context)
    }
}

impl ByteStream for ShapedStream {
    type Reader = ShapedRead;
    type Writer = CountedWrite;

    fn split_stream(self) -> (Self::Reader, Self::Writer) {
        (self.read, self.write)
    }
}
