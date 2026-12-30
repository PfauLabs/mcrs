use crate::frame_jobs::TransformRequest;
use crate::frame_output::{POOLED_BATCH_BYTES, packet_id};
use crate::inbound;
use crate::inbound::InboundReceiver;
use crate::inbound::InboundSender;
use crate::inbound::Refused;
use crate::keep_alive::{AnswerCheck, Beat, Heartbeat, heartbeat};
#[cfg(not(target_family = "wasm"))]
use crate::outbound::OutboundReceiver;
use crate::outbound::{
    AppendError, FrameBuffers, FrameWriter, FramedBatch, Framing, FramingJob, Handed,
    OutboundBatch, PhaseIds, StartFraming, Stop, TransformLoan, WirePhase, WriterQueue,
};
use crate::packet_io_error::PacketIoError;
use crate::session_end::{ConnectionPackets, EndReason, KeepAliveSource, SendError};
use crate::shared_frames::{
    FormState, FrameTarget, FrameUse, MadeForm, NoFrame, Recipients, SharedAppend, SharedBlocks,
    SharedFrames, SharedShape,
};
use crate::traffic::{EndReport, Ends, LinkSide, LinkState, count};
#[cfg(not(target_family = "wasm"))]
use crate::writer_wakes::WriterWakes;
use crate::{Instant, ReceivedPacket, TrafficMeter};
use bytes::{Bytes, BytesMut};
use mcrs_minecraft_cipher::{StreamDecryptor, StreamEncryptor, StreamKey};
use mcrs_minecraft_key_exchange::StreamKeyPair;
use mcrs_minecraft_move_validate::{MoveGuard, Verdict};
use mcrs_minecraft_protocol::configuration::ServerboundFinishConfiguration;
use mcrs_minecraft_protocol::frame::{
    Budget, CloseClass, FrameTransform, Identity, MAX_SOURCES_WITHOUT_OUTPUT, PacketFrame,
    PacketHead, PacketLife, PreparedPart, Subjects, TransformFault, Translated,
};
use mcrs_minecraft_protocol::game::ServerboundConfigurationAcknowledged;
use mcrs_minecraft_protocol::login::GameProfile;
use mcrs_minecraft_protocol::login::ServerboundLoginAcknowledged;
use mcrs_minecraft_protocol::login::{ClientboundLoginFinished, LoginCompression, OptionFlags};
use mcrs_minecraft_protocol::login_26_3;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{
    CompressionThreshold, ConnectionState, Context as _, Decode, Encode, PackedPacket, Packet,
    PacketDecoder, PacketEncoder, PacketError, PacketSide, PacketUnpacker, VarInt, WritePacket,
};
use mcrs_minecraft_protocol::{EndpointProfile, SwitchMode};
use std::future::poll_fn;
use std::io;
use std::io::ErrorKind;
use std::mem::{self, MaybeUninit};
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::pin::pin;
use std::sync::Arc;
use std::task::{Poll, ready};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::sync::{Notify, oneshot, watch};
use tracing::warn;

#[cfg(not(target_family = "wasm"))]
pub trait MaybeSend: Send {}
#[cfg(not(target_family = "wasm"))]
impl<T: Send> MaybeSend for T {}
#[cfg(target_family = "wasm")]
pub trait MaybeSend {}
#[cfg(target_family = "wasm")]
impl<T> MaybeSend for T {}

const STALLED_WRITE: Duration = Duration::from_secs(30);

#[cfg(not(target_family = "wasm"))]
pub const CLOSE_TIMEOUT: Duration = Duration::from_secs(30);

const HAS_TIMER: bool = cfg!(not(target_family = "wasm"));

pub trait ByteStream: Sized + AsyncRead + AsyncWrite + Unpin + MaybeSend + 'static {
    type Reader: AsyncRead + Unpin + MaybeSend + 'static;
    type Writer: AsyncWrite + Unpin + MaybeSend + 'static;

    fn split_stream(self) -> (Self::Reader, Self::Writer);

    #[cfg(not(target_family = "wasm"))]
    fn into_tcp(self) -> Result<tokio::net::TcpStream, Self> {
        Err(self)
    }
}

#[cfg(not(target_family = "wasm"))]
impl ByteStream for tokio::net::TcpStream {
    type Reader = tokio::net::tcp::OwnedReadHalf;
    type Writer = tokio::net::tcp::OwnedWriteHalf;

    fn split_stream(self) -> (Self::Reader, Self::Writer) {
        self.into_split()
    }

    fn into_tcp(self) -> Result<tokio::net::TcpStream, Self> {
        Ok(self)
    }
}

pub struct PacketIo<S> {
    stream: S,
    enc: PacketEncoder,
    dec: PacketDecoder,
    buf: Bytes,
    inbound: CompressionThreshold,
    outbound: CompressionThreshold,
    announced: CompressionThreshold,
    inbound_cipher: Option<StreamDecryptor>,
    outbound_cipher: Option<StreamEncryptor>,
    wake: Option<flume::Sender<()>>,
}

const READ_BUF_SIZE: usize = 4096;

const MIN_READ_SIZE: usize = READ_BUF_SIZE / 4;

pub(crate) const OUTBOUND_CHANNEL_CAPACITY: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inbound {
    FromClient,
    FromServer,
}

impl Inbound {
    fn capacity(self) -> usize {
        match self {
            Self::FromClient => 256,
            Self::FromServer => 65_536,
        }
    }

    fn payload_budget(self) -> usize {
        match self {
            Self::FromClient => 4 * 1024 * 1024,
            Self::FromServer => 64 * 1024 * 1024,
        }
    }
}

#[cfg(not(target_family = "wasm"))]
impl PacketIo<tokio::net::TcpStream> {
    pub async fn connect(server: SocketAddr) -> io::Result<Self> {
        let stream = tokio::net::TcpStream::connect(server).await?;
        stream.set_nodelay(true)?;
        Ok(Self::new(stream))
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> PacketIo<S> {
    pub fn new(stream: S) -> Self {
        Self {
            stream,
            enc: PacketEncoder::new(),
            dec: PacketDecoder::new(),
            buf: Bytes::new(),
            inbound: CompressionThreshold::default(),
            outbound: CompressionThreshold::default(),
            announced: CompressionThreshold(0),
            inbound_cipher: None,
            outbound_cipher: None,
            wake: None,
        }
    }

    #[must_use]
    pub fn with_pre_game_wake(self, wake: Option<flume::Sender<()>>) -> Self {
        Self { wake, ..self }
    }

    pub fn switch_cipher_inbound(&mut self, key: &StreamKey) {
        self.inbound_cipher
            .get_or_insert_with(|| StreamDecryptor::new(key));
    }

    pub fn switch_cipher_outbound(&mut self, key: &StreamKey) {
        self.outbound_cipher
            .get_or_insert_with(|| StreamEncryptor::new(key));
    }

    pub fn switch_cipher(&mut self, keys: &StreamKeyPair) {
        self.switch_cipher_inbound(&keys.inbound);
        self.switch_cipher_outbound(&keys.outbound);
    }

    #[must_use]
    pub fn cipher_inbound_is_on(&self) -> bool {
        self.inbound_cipher.is_some()
    }

    pub fn compression_announced(
        &mut self,
        threshold: CompressionThreshold,
        switch_mode: SwitchMode,
    ) {
        match switch_mode {
            SwitchMode::Immediate => {
                self.inbound = threshold;
                self.outbound = threshold;
            }
            SwitchMode::Acknowledged => self.announced = threshold,
        }
    }

    pub async fn acknowledge_login(&mut self, options: OptionFlags) -> Result<(), PacketIoError> {
        self.apply_options(options, &ServerboundLoginAcknowledged, None)
            .await
    }

    pub async fn apply_options<P>(
        &mut self,
        options: OptionFlags,
        acknowledgement: &P,
        keys: Option<&StreamKeyPair>,
    ) -> Result<(), PacketIoError>
    where
        P: Packet + Encode,
    {
        let cipher = if options.cipher() {
            if self.cipher_inbound_is_on() {
                return Err(PacketIoError::CipherAlreadyOn);
            }
            let keys = keys.ok_or(PacketIoError::CipherWithoutKeys)?;
            self.switch_cipher_inbound(&keys.inbound);
            Some(keys)
        } else {
            None
        };
        let compression = options.compression().then_some(self.announced);
        if let Some(threshold) = compression {
            self.inbound = threshold;
        }
        self.send_packet(acknowledgement).await?;
        if let Some(keys) = cipher {
            self.switch_cipher_outbound(&keys.outbound);
        }
        if let Some(threshold) = compression {
            self.outbound = threshold;
        }
        Ok(())
    }

    pub async fn recv_frame(&mut self) -> Result<(i32, Bytes), PacketIoError> {
        loop {
            if let Some(frame) = self.dec.try_next_packet(self.inbound)? {
                return Ok((frame.id, frame.body));
            }

            self.dec.reserve(READ_BUF_SIZE);
            let mut buf = self.dec.take_capacity();
            if self.stream.read_buf(&mut buf).await? == 0 {
                return Err(io::Error::from(ErrorKind::UnexpectedEof).into());
            }
            if let Some(cipher) = &mut self.inbound_cipher {
                cipher.decrypt(&mut buf);
            }
            self.dec.queue_bytes(buf);
        }
    }

    pub async fn close(mut self) -> io::Result<()> {
        self.stream.shutdown().await?;
        let mut scratch = [0; READ_BUF_SIZE];
        while self.stream.read(&mut scratch).await? != 0 {}
        Ok(())
    }

    pub async fn send_packet<P>(&mut self, pkt: &P) -> Result<(), PacketIoError>
    where
        P: Packet + Encode,
    {
        self.enc.append_packet(pkt, self.outbound)?;
        Ok(self.flush().await?)
    }

    pub async fn send_encoded(&mut self, frame: &[u8]) -> io::Result<()> {
        self.stream.write_all(frame).await
    }

    pub async fn flush(&mut self) -> io::Result<()> {
        let mut framed = self.enc.take();
        if let Some(cipher) = &mut self.outbound_cipher {
            cipher.encrypt(&mut framed);
        }
        self.stream.write_all(&framed).await
    }

    pub async fn recv_packet<'a, P>(&'a mut self) -> Result<P, PacketIoError>
    where
        P: Packet + Decode<'a>,
    {
        let (id, body) = self.recv_frame().await?;
        if id != P::ID {
            return Err(PacketIoError::UnexpectedPacket {
                expected: P::NAME,
                expected_id: P::ID,
                received: id,
            });
        }
        self.buf = body;
        Ok(decode_body(&self.buf)?)
    }

    pub fn into_raw_connection<T: FrameTransform + MaybeSend>(
        self,
        peer: Peer,
        profile: &'static EndpointProfile,
        inbound: Inbound,
        transform: T,
        own: Option<ConnectionPackets>,
        framing: Framing<T>,
    ) -> RawConnection<T>
    where
        S: ByteStream,
    {
        let (stream, io) = self.replace_stream(());
        let (reader, writer) = stream.split_stream();
        let (_, io) = io.replace_stream(writer);
        let (connection, reading) =
            io.start_writer(peer, profile, inbound, transform, own, framing);
        spawn_reader(reader, reading);
        connection
    }
}

impl<S> PacketIo<S> {
    pub fn replace_stream<N>(self, stream: N) -> (S, PacketIo<N>) {
        let Self {
            stream: old,
            enc,
            dec,
            buf,
            inbound,
            outbound,
            announced,
            inbound_cipher,
            outbound_cipher,
            wake,
        } = self;
        let io = PacketIo {
            stream,
            enc,
            dec,
            buf,
            inbound,
            outbound,
            announced,
            inbound_cipher,
            outbound_cipher,
            wake,
        };
        (old, io)
    }

    pub fn start_writer<T: FrameTransform + MaybeSend>(
        self,
        peer: Peer,
        profile: &'static EndpointProfile,
        inbound: Inbound,
        transform: T,
        own: Option<ConnectionPackets>,
        framing: Framing<T>,
    ) -> (RawConnection<T>, Reading<T>)
    where
        S: AsyncWrite + Unpin + MaybeSend + 'static,
    {
        let link = watch::Sender::<LinkState>::default();
        let link_state = link.subscribe();
        let (incoming_sender, incoming_receiver) =
            inbound::channel(inbound.capacity(), inbound.payload_budget(), link.clone());
        let (outgoing_sender, outgoing_receiver) = flume::unbounded();
        let signal = Arc::new(Notify::new());
        let from_client = inbound == Inbound::FromClient;

        let queue = WriterQueue::new(self.outbound, transform.clone());
        let writer_end = EndReport::new(link.clone(), LinkSide::Writer);
        let (release, released) = oneshot::channel();
        let (inbound_switch, switches) = flume::unbounded();
        let beats = own
            .as_ref()
            .is_some_and(|own| own.keep_alive == KeepAliveSource::Connection)
            && HAS_TIMER;
        let (heartbeat, answers) = beats.then(|| heartbeat(link.clone())).unzip();
        let writer = WriterTask {
            writer: PacedWriter {
                sink: self.stream,
                stall: (from_client && HAS_TIMER).then_some(STALLED_WRITE),
                link: link.clone(),
            },
            signal: Arc::clone(&signal),
            heartbeat,
            start: framing.start,
        };
        let frame_writer = FrameWriter::new(self.enc, self.outbound, transform.clone())
            .with_cipher(self.outbound_cipher)
            .with_frame_hook(framing.hook)
            .with_disconnect(own.map(|own| own.disconnect), profile);

        let frames = FrameReader {
            raw: self.dec.into_unread(),
            state: InboundState::new(
                self.inbound,
                from_client.then_some(ConnectionState::Login),
                self.inbound_cipher.map(Box::new),
            ),
            switches: Some(switches),
            transform,
            answers,
            link,
            uncounted: Received::default(),
            wake: self.wake,
            last: None,
            sources: 0,
            held: None,
        };
        let reading = Reading {
            frames,
            sender: incoming_sender,
        };
        spawn_writer(
            writer,
            Box::new(frame_writer),
            outgoing_receiver,
            writer_end,
            released,
        );

        let connection = RawConnection {
            outgoing: outgoing_sender,
            outgoing_capacity: OUTBOUND_CHANNEL_CAPACITY,
            release: Some(release),
            recv: incoming_receiver,
            peer,
            profile,
            announced_compression: None,
            client_phase: WirePhase::Login,
            signal,
            ends: Ends::default(),
            end: None,
            closes: from_client,
            inbound_switch: Some(inbound_switch),
            play_switch: None,
            queue,
            link: link_state,
        };
        (connection, reading)
    }
}

impl<S> WritePacket for PacketIo<S> {
    type Error = PacketError;

    fn write_packet_fallible<P>(&mut self, packet: &P) -> Result<(), PacketError>
    where
        P: Encode + Packet,
    {
        self.enc.append_packet(packet, self.outbound)
    }
}

pub(crate) fn decode_body<'a, P: Decode<'a> + Packet>(
    body: &'a [u8],
) -> mcrs_minecraft_protocol::Result<P> {
    decode_named(body, P::NAME)
}

pub(crate) fn decode_named<'a, T: Decode<'a>>(
    body: &'a [u8],
    packet: &'static str,
) -> mcrs_minecraft_protocol::Result<T> {
    mcrs_minecraft_protocol::wire::decode_whole(body).with_context(|| format!("reading {packet}"))
}

struct FrameReader<T: FrameTransform> {
    raw: BytesMut,
    state: InboundState,
    switches: Option<flume::Receiver<InboundSwitch<T::InboundFact>>>,
    transform: T,
    answers: Option<AnswerCheck>,
    link: watch::Sender<LinkState>,
    uncounted: Received,
    wake: Option<flume::Sender<()>>,
    last: Option<Instant>,
    sources: u32,
    held: Option<Box<Decoding<T>>>,
}

impl<T: FrameTransform> Drop for FrameReader<T> {
    fn drop(&mut self) {
        self.count_received();
    }
}

pub struct Decoding<T: FrameTransform> {
    dec: PacketDecoder,
    translated: Vec<PacketFrame>,
    pending: Option<Pending>,
    buffers: T::Buffers,
}

#[derive(Default)]
struct Received {
    bytes: u64,
    frames: u64,
}

struct Pending {
    packet: ReceivedPacket,
    pre_game: bool,
}

impl<T: FrameTransform> Default for Decoding<T> {
    fn default() -> Self {
        Self {
            dec: PacketDecoder::new(),
            translated: Vec::new(),
            pending: None,
            buffers: T::Buffers::default(),
        }
    }
}

pub struct Reading<T: FrameTransform> {
    frames: FrameReader<T>,
    sender: InboundSender,
}

impl<T: FrameTransform> Reading<T> {
    pub fn receive(&mut self, bytes: &[u8]) {
        self.frames.receive(bytes);
    }

    pub fn advance(&mut self, scratch: &mut Decoding<T>) -> Result<Step, EndReason> {
        self.frames.advance(&mut self.sender, scratch)
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn take_connection(&mut self) -> Option<oneshot::Receiver<()>> {
        self.sender.take_receiver()
    }

    pub fn end(self, reason: EndReason) {
        report_end(&self.sender, reason);
    }
}

fn spawn_reader<R, T>(mut reader: R, reading: Reading<T>)
where
    R: AsyncRead + Unpin + MaybeSend + 'static,
    T: FrameTransform + MaybeSend,
{
    let Reading {
        mut frames,
        mut sender,
    } = reading;
    #[cfg(not(target_family = "wasm"))]
    tokio::spawn(async move {
        read_until_closed(&mut reader, &mut frames, &mut sender).await;
        drop(frames);
        drop(sender);
        drain(&mut reader).await;
    });
    #[cfg(target_family = "wasm")]
    wasm_bindgen_futures::spawn_local(async move {
        reader_loop(&mut reader, &mut frames, &mut sender).await;
    });
}

#[cfg(not(target_family = "wasm"))]
async fn read_until_closed<R: AsyncRead + Unpin, T: FrameTransform>(
    reader: &mut R,
    frames: &mut FrameReader<T>,
    incoming_sender: &mut InboundSender,
) {
    let receiver = incoming_sender.take_receiver();
    let receiver_dropped = async {
        if let Some(receiver) = receiver {
            let _ = receiver.await;
        }
    };
    tokio::select! {
        () = reader_loop(reader, frames, incoming_sender) => {}
        () = receiver_dropped => {}
    }
}

#[cfg(not(target_family = "wasm"))]
async fn drain<R: AsyncRead + Unpin>(reader: &mut R) {
    let draining = async {
        let mut scratch = vec![0; READ_BUF_SIZE];
        while matches!(reader.read(&mut scratch).await, Ok(n) if n != 0) {}
    };
    if tokio::time::timeout(CLOSE_TIMEOUT, draining).await.is_err() {
        tracing::debug!(
            "the peer kept sending after the connection closed; the read side was dropped"
        );
    }
}

async fn reader_loop<R: AsyncRead + Unpin, T: FrameTransform>(
    reader: &mut R,
    frames: &mut FrameReader<T>,
    incoming_sender: &mut InboundSender,
) {
    let reason = read_frames(reader, frames, incoming_sender).await;
    report_end(incoming_sender, reason);
}

fn report_end(sender: &InboundSender, reason: EndReason) {
    if !matches!(reason, EndReason::PeerClosed) {
        warn!("the reader ends the session: {reason}");
    }
    sender.end(reason);
}

async fn read_frames<R: AsyncRead + Unpin, T: FrameTransform>(
    reader: &mut R,
    frames: &mut FrameReader<T>,
    incoming_sender: &mut InboundSender,
) -> EndReason {
    loop {
        let next = match frames.advance_alone(incoming_sender) {
            Ok(Step::NeedsBytes) => frames.read_more(reader).await,
            Ok(Step::Held) => frames.next_switch().await,
            Ok(Step::Full) => incoming_sender
                .room()
                .await
                .map_err(|_| EndReason::Internal),
            Err(reason) => Err(reason),
        };
        if let Err(reason) = next {
            return reason;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    NeedsBytes,
    Held,
    Full,
}

impl<T: FrameTransform> FrameReader<T> {
    fn advance_alone(&mut self, sender: &mut InboundSender) -> Result<Step, EndReason> {
        self.advance(sender, &mut Decoding::default())
    }

    fn advance(
        &mut self,
        sender: &mut InboundSender,
        scratch: &mut Decoding<T>,
    ) -> Result<Step, EndReason> {
        let mut held = self.held.take();
        let step = self.decode(sender, held.as_deref_mut().unwrap_or(&mut *scratch));
        self.count_received();
        match step {
            Ok(Step::NeedsBytes) => {}
            Ok(Step::Held | Step::Full) => {
                self.held = Some(held.unwrap_or_else(|| Box::new(mem::take(scratch))));
            }
            Err(_) => drop(mem::take(scratch)),
        }
        step
    }

    fn count_received(&mut self) {
        let Received { bytes, frames } = mem::take(&mut self.uncounted);
        count(&self.link, |traffic| {
            traffic.received_bytes = traffic.received_bytes.saturating_add(bytes);
            traffic.received_frames = traffic.received_frames.saturating_add(frames);
        });
    }

    fn decode(
        &mut self,
        sender: &mut InboundSender,
        decoding: &mut Decoding<T>,
    ) -> Result<Step, EndReason> {
        let Self {
            raw,
            state,
            switches,
            transform,
            answers,
            link: _,
            uncounted,
            wake,
            last,
            sources,
            held: _,
        } = self;
        let Decoding {
            dec,
            translated,
            pending,
            buffers,
        } = decoding;
        let mut unchanged = None;
        let mut read_at = None;
        if !state.held {
            state.sync(switches, raw, transform)?;
        }
        loop {
            if let Some(Pending { packet, pre_game }) = pending.take() {
                match sender.try_send(packet) {
                    Ok(()) => {}
                    Err(Refused::Full(packet)) => {
                        *pending = Some(Pending { packet, pre_game });
                        return Ok(Step::Full);
                    }
                    Err(Refused::Closed) => return Err(EndReason::Internal),
                }
                if pre_game && let Some(wake) = wake.as_ref() {
                    let _ = wake.try_send(());
                }
            }
            if let Some(frame) = unchanged.take().or_else(|| translated.pop()) {
                state.frame_done(frame.id, raw);
                let now = *read_at.get_or_insert_with(Instant::now);
                let timestamp = last
                    .and_then(|last| last.checked_add(Duration::from_nanos(1)))
                    .map_or(now, |next| next.max(now));
                *last = Some(timestamp);
                if let (Some(answers), Some(client_state)) = (answers.as_ref(), state.client_state)
                {
                    answers.received(client_state, frame.id, &frame.body, timestamp)?;
                }
                let pre_game = state
                    .client_state
                    .is_some_and(|state| state != ConnectionState::Game);
                let verdict = state.judge(frame.id, &frame.body);
                *pending = Some(Pending {
                    packet: ReceivedPacket {
                        timestamp,
                        id: frame.id,
                        payload: frame.body,
                        verdict,
                        sources: mem::take(sources),
                    },
                    pre_game,
                });
                continue;
            }
            if state.held && !state.sync(switches, raw, transform)? {
                return Ok(Step::Held);
            }
            let frame = match dec.try_next_packet(state.compression) {
                Ok(Some(frame)) => frame,
                Ok(None) => {
                    if let Some(end) = frame_end(raw) {
                        dec.queue_bytes(raw.split_to(end));
                        continue;
                    }
                    if raw.is_empty() {
                        *raw = BytesMut::new();
                    }
                    return Ok(Step::NeedsBytes);
                }
                Err(error) => return Err(EndReason::Frame(error)),
            };
            uncounted.frames = uncounted.frames.saturating_add(1);
            *sources = sources.saturating_add(1);
            match transform.inbound(&frame, translated, buffers) {
                Ok(Translated::Unchanged) => unchanged = Some(frame),
                Ok(Translated::Written) if translated.is_empty() => {
                    if *sources > MAX_SOURCES_WITHOUT_OUTPUT {
                        return Err(EndReason::Budget(Budget::Sources { count: *sources }));
                    }
                }
                Ok(Translated::Written) => translated.reverse(),
                Err(fault) => return Err(EndReason::Transform(fault)),
            }
        }
    }

    async fn next_switch(&mut self) -> Result<(), EndReason> {
        let switches = self.switches.as_ref().ok_or(EndReason::Internal)?;
        let switch = switches
            .recv_async()
            .await
            .map_err(|_| EndReason::Internal)?;
        self.state.apply(switch, &mut self.raw, &mut self.transform);
        Ok(())
    }

    fn receive(&mut self, bytes: &[u8]) {
        self.raw.extend_from_slice(bytes);
        self.received(bytes.len());
    }

    fn received(&mut self, read: usize) {
        self.uncounted.bytes = self.uncounted.bytes.saturating_add(read as u64);
        let start = self.raw.len().saturating_sub(read);
        self.state.decrypt_from(&mut self.raw, start);
    }

    async fn read_more<R: AsyncRead + Unpin>(&mut self, reader: &mut R) -> Result<(), EndReason> {
        let raw = &mut self.raw;
        let read = if raw.is_empty() {
            read_idle(reader, raw).await
        } else {
            if raw.capacity() - raw.len() < MIN_READ_SIZE {
                raw.reserve(READ_BUF_SIZE);
            }
            reader.read_buf(raw).await
        };
        match read {
            Ok(0) => Err(EndReason::PeerClosed),
            Ok(read) => {
                self.received(read);
                Ok(())
            }
            Err(error) => Err(EndReason::Io(error.kind())),
        }
    }
}

async fn read_idle<R: AsyncRead + Unpin>(reader: &mut R, raw: &mut BytesMut) -> io::Result<usize> {
    poll_fn(|cx| {
        let mut chunk = [MaybeUninit::<u8>::uninit(); READ_BUF_SIZE];
        let mut buf = ReadBuf::uninit(&mut chunk);
        ready!(Pin::new(&mut *reader).poll_read(cx, &mut buf))?;
        raw.extend_from_slice(buf.filled());
        Poll::Ready(Ok(buf.filled().len()))
    })
    .await
}

const MAX_LENGTH_PREFIX_BYTES: usize = 3;

fn frame_end(bytes: &[u8]) -> Option<usize> {
    let mut length = 0usize;
    for (width, byte) in bytes.iter().take(MAX_LENGTH_PREFIX_BYTES).enumerate() {
        length |= usize::from(byte & 0x7f) << (7 * width);
        if byte & 0x80 == 0 {
            let end = width + 1 + length;
            return (bytes.len() >= end).then_some(end);
        }
    }
    (bytes.len() >= MAX_LENGTH_PREFIX_BYTES).then_some(bytes.len())
}

struct InboundState {
    compression: CompressionThreshold,
    compression_after: Option<(i32, CompressionThreshold)>,
    client_state: Option<ConnectionState>,
    move_guard: MoveGuard,
    cipher: Option<Box<StreamDecryptor>>,
    cipher_after: Option<(i32, StreamKey)>,
    hold_after: Option<i32>,
    held: bool,
}

impl InboundState {
    fn new(
        compression: CompressionThreshold,
        client_state: Option<ConnectionState>,
        cipher: Option<Box<StreamDecryptor>>,
    ) -> Self {
        Self {
            compression,
            compression_after: None,
            client_state,
            move_guard: MoveGuard::default(),
            cipher,
            cipher_after: None,
            hold_after: None,
            held: false,
        }
    }

    fn sync<T: FrameTransform>(
        &mut self,
        switches: &mut Option<flume::Receiver<InboundSwitch<T::InboundFact>>>,
        raw: &mut BytesMut,
        transform: &mut T,
    ) -> Result<bool, EndReason> {
        while let Some(receiver) = switches {
            match receiver.try_recv() {
                Ok(switch) => self.apply(switch, raw, transform),
                Err(flume::TryRecvError::Empty) => return Ok(!self.held),
                Err(flume::TryRecvError::Disconnected) => *switches = None,
            }
        }
        if self.held {
            return Err(EndReason::Internal);
        }
        Ok(true)
    }

    fn apply<T: FrameTransform>(
        &mut self,
        switch: InboundSwitch<T::InboundFact>,
        raw: &mut BytesMut,
        transform: &mut T,
    ) {
        match switch {
            InboundSwitch::Now(threshold) => self.compression = threshold,
            InboundSwitch::After {
                packet_id,
                threshold,
            } => self.compression_after = Some((packet_id, threshold)),
            InboundSwitch::Cipher(key) => self.start_cipher(&key, raw),
            InboundSwitch::CipherAfter { packet_id, key } => {
                self.cipher_after = Some((packet_id, key));
            }
            InboundSwitch::HoldAfter { packet_id } => self.hold_after = Some(packet_id),
            InboundSwitch::Fact(fact) => transform.apply_inbound_fact(fact),
        }
    }

    fn frame_done(&mut self, id: i32, raw: &mut BytesMut) {
        if let Some((packet_id, threshold)) = self.compression_after
            && id == packet_id
        {
            self.compression = threshold;
            self.compression_after = None;
        }
        if let Some((_, key)) = self.cipher_after.take_if(|(packet_id, _)| *packet_id == id) {
            self.start_cipher(&key, raw);
        }
        if self.hold_after == Some(id) && self.cipher.is_none() {
            self.hold_after = None;
            self.held = true;
        }
    }

    fn judge(&mut self, frame_id: i32, body: &[u8]) -> Option<Verdict> {
        let verdict = (self.client_state == Some(ConnectionState::Game))
            .then(|| self.move_guard.check(frame_id, body));
        self.client_state = self
            .client_state
            .map(|state| client_state_after(state, frame_id));
        if self.client_state != Some(ConnectionState::Game) {
            self.move_guard = MoveGuard::default();
        }
        verdict
    }

    fn start_cipher(&mut self, key: &StreamKey, raw: &mut BytesMut) {
        self.held = false;
        if self.cipher.is_some() {
            return;
        }
        let mut cipher = Box::new(StreamDecryptor::new(key));
        cipher.decrypt(raw);
        self.cipher = Some(cipher);
    }

    fn decrypt_from(&mut self, raw: &mut BytesMut, start: usize) {
        if let (Some(cipher), Some(tail)) = (&mut self.cipher, raw.get_mut(start..)) {
            cipher.decrypt(tail);
        }
    }
}

type Released<T> = oneshot::Receiver<Box<RawConnection<T>>>;

fn report_stop(end: &EndReport, stop: Option<Stop>) -> Result<(), EndReason> {
    let Some(Stop::Ended(reason)) = stop else {
        return Ok(());
    };
    end.send(reason);
    Err(reason)
}

struct WriterTask<W, T: FrameTransform> {
    writer: PacedWriter<W>,
    signal: Arc<Notify>,
    heartbeat: Option<Heartbeat>,
    start: Option<StartFraming<T>>,
}

fn spawn_writer<W, T>(
    mut task: WriterTask<W, T>,
    frames: Box<FrameWriter<T>>,
    batches: flume::Receiver<Handed>,
    end: EndReport,
    released: Released<T>,
) where
    W: AsyncWrite + Unpin + MaybeSend + 'static,
    T: FrameTransform + MaybeSend,
{
    #[cfg(not(target_family = "wasm"))]
    tokio::spawn(async move {
        let mut released = released;
        write_until_closed(&mut task, frames, batches, &end, &mut released).await;
        drop(task);
        drop(end);
        if !released.is_terminated()
            && let Ok(connection) = released.await
        {
            drop(connection);
        }
    });
    #[cfg(target_family = "wasm")]
    drop(released);
    #[cfg(target_family = "wasm")]
    wasm_bindgen_futures::spawn_local(async move {
        writer_loop(&mut task, frames, batches, &end).await;
    });
}

#[cfg(not(target_family = "wasm"))]
async fn write_until_closed<W: AsyncWrite + Unpin, T: FrameTransform>(
    task: &mut WriterTask<W, T>,
    frames: Box<FrameWriter<T>>,
    batches: flume::Receiver<Handed>,
    end: &EndReport,
    released: &mut Released<T>,
) {
    let mut writing = pin!(writer_loop(task, frames, batches, end));
    tokio::select! {
        () = &mut writing => return,
        connection = released => drop(connection),
    }
    let closing = Box::pin(tokio::time::timeout(CLOSE_TIMEOUT, writing));
    if closing.await.is_err() {
        tracing::debug!(
            "the peer did not take its last packets after the connection closed; they were dropped"
        );
    }
}

async fn writer_loop<W: AsyncWrite + Unpin, T: FrameTransform>(
    task: &mut WriterTask<W, T>,
    frames: Box<FrameWriter<T>>,
    batches: flume::Receiver<Handed>,
    end: &EndReport,
) {
    let written = write_batches(task, frames, batches, end).await;
    task.heartbeat = None;
    if let Err(reason) = written {
        end.send(reason);
        if reason.socket_lost() {
            return;
        }
    }
    if let Err(reason) = task.writer.shutdown().await
        && written.is_ok()
    {
        end.send(reason);
    }
}

async fn write_batches<W: AsyncWrite + Unpin, T: FrameTransform>(
    task: &mut WriterTask<W, T>,
    mut frames: Box<FrameWriter<T>>,
    batches: flume::Receiver<Handed>,
    end: &EndReport,
) -> Result<(), EndReason> {
    let WriterTask {
        writer,
        signal,
        heartbeat,
        start,
    } = task;
    let mut idle = false;
    loop {
        if let (Some(heartbeat), Some(phase)) = (heartbeat.as_mut(), frames.phase()) {
            heartbeat.follow(phase);
        }
        let beat = next_beat(heartbeat.as_mut(), signal, idle).await;
        if let Some(heartbeat) = heartbeat.as_mut()
            && beat != Beat::Wait
        {
            writer.flush().await?;
            let stop = if beat == Beat::Challenge {
                frames.challenge(heartbeat.challenge())
            } else {
                Some(frames.time_out())
            };
            writer.write(&mut frames, report_stop(end, stop)).await?;
            writer.flush().await?;
        }
        let next = batches.try_recv();
        idle = matches!(next, Err(flume::TryRecvError::Empty));
        match next {
            Ok(Handed::Batch(batch)) => {
                let framed = writer.frame(*start, frames, batch).await?;
                frames = framed.writer;
                let stop = framed.stop;
                writer.write(&mut frames, report_stop(end, stop)).await?;
                if stop.is_some() {
                    return Ok(());
                }
            }
            Err(flume::TryRecvError::Empty) => {
                frames.release_idle_buffers();
                writer.flush().await?;
            }
            Ok(Handed::Closed) | Err(flume::TryRecvError::Disconnected) => return Ok(()),
        }
    }
}

async fn next_beat(heartbeat: Option<&mut Heartbeat>, signal: &Notify, idle: bool) -> Beat {
    let work = async {
        if idle {
            signal.notified().await;
        }
    };
    let Some(heartbeat) = heartbeat else {
        work.await;
        return Beat::Wait;
    };
    tokio::select! {
        biased;
        beat = heartbeat.beat() => beat,
        () = work => Beat::Wait,
    }
}

struct PacedWriter<W> {
    sink: W,
    stall: Option<Duration>,
    link: watch::Sender<LinkState>,
}

impl<W: AsyncWrite + Unpin> PacedWriter<W> {
    async fn write<T: FrameTransform>(
        &mut self,
        frames: &mut FrameWriter<T>,
        ended: Result<(), EndReason>,
    ) -> Result<(), EndReason> {
        let made = frames.take_frames();
        count(&self.link, |traffic| {
            traffic.sent_frames = traffic.sent_frames.saturating_add(made);
        });
        let count_sent = |bytes: usize| {
            count(&self.link, |traffic| {
                traffic.sent_bytes = traffic.sent_bytes.saturating_add(bytes as u64);
            });
        };
        let step = pin!(frames.write_to(&mut self.sink, count_sent));
        ended.and(in_time(self.stall, step).await)
    }

    async fn frame<T: FrameTransform>(
        &mut self,
        start: Option<StartFraming<T>>,
        frames: Box<FrameWriter<T>>,
        batch: OutboundBatch,
    ) -> Result<FramedBatch<T>, EndReason> {
        let start = start.filter(|_| frames.works_at_least(&batch, POOLED_BATCH_BYTES));
        let (frames, batch) = if let Some(start) = start {
            let (job, answer) = FramingJob::new(frames, batch);
            match start(job) {
                Ok(()) => {
                    let framed = answer.await.map_err(|_| EndReason::Internal)?;
                    self.count_framed(&framed, Some(framed.time.wait));
                    return Ok(framed);
                }
                Err(refused) => refused.into_parts(),
            }
        } else {
            (frames, batch)
        };
        let framed = FramedBatch::new(frames, batch, Instant::now());
        self.count_framed(&framed, None);
        Ok(framed)
    }

    fn count_framed<T: FrameTransform>(
        &self,
        framed: &FramedBatch<T>,
        pool_wait: Option<Duration>,
    ) {
        let work = framed.work as u64;
        count(&self.link, |traffic| {
            traffic.framing = traffic.framing.saturating_add(framed.time.run);
            if let Some(wait) = pool_wait {
                traffic.pooled_batches = traffic.pooled_batches.saturating_add(1);
                traffic.pooled_bytes = traffic.pooled_bytes.saturating_add(work);
                traffic.pool_wait = traffic.pool_wait.saturating_add(wait);
            } else {
                traffic.writer_bytes = traffic.writer_bytes.saturating_add(work);
            }
        });
    }

    async fn flush(&mut self) -> Result<(), EndReason> {
        in_time(self.stall, self.sink.flush()).await
    }

    async fn shutdown(&mut self) -> Result<(), EndReason> {
        in_time(self.stall, self.sink.shutdown()).await
    }
}

async fn in_time(
    limit: Option<Duration>,
    step: impl Future<Output = io::Result<()>>,
) -> Result<(), EndReason> {
    let done = match limit {
        Some(limit) => tokio::time::timeout(limit, step)
            .await
            .map_err(|_| EndReason::Stalled)?,
        None => step.await,
    };
    done.map_err(|error| EndReason::Io(error.kind()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Peer {
    Known(SocketAddr),
    BehindProxy(SocketAddr),
}

impl Peer {
    #[must_use]
    pub fn known_ip(self) -> Option<IpAddr> {
        match self {
            Self::Known(address) => Some(address.ip().to_canonical()),
            Self::BehindProxy(_) => None,
        }
    }

    #[must_use]
    pub fn nearest_addr(self) -> SocketAddr {
        match self {
            Self::Known(address) | Self::BehindProxy(address) => address,
        }
    }

    #[must_use]
    pub fn with_client_ip(self, ip: IpAddr) -> Self {
        Self::Known(SocketAddr::new(ip, self.nearest_addr().port()))
    }
}

pub struct RawConnection<T: FrameTransform = Identity> {
    outgoing: flume::Sender<Handed>,
    outgoing_capacity: usize,
    release: Option<oneshot::Sender<Box<Self>>>,
    recv: InboundReceiver,
    peer: Peer,
    profile: &'static EndpointProfile,
    announced_compression: Option<CompressionThreshold>,
    client_phase: WirePhase,
    queue: WriterQueue<T>,
    signal: Arc<Notify>,
    ends: Ends,
    end: Option<EndReason>,
    closes: bool,
    inbound_switch: Option<flume::Sender<InboundSwitch<T::InboundFact>>>,
    play_switch: Option<flume::Sender<InboundSwitch<T::InboundFact>>>,
    link: watch::Receiver<LinkState>,
}

struct HandOver {
    sent: bool,
    room: bool,
}

enum InboundSwitch<F> {
    Now(CompressionThreshold),
    After {
        packet_id: i32,
        threshold: CompressionThreshold,
    },
    Cipher(StreamKey),
    CipherAfter {
        packet_id: i32,
        key: StreamKey,
    },
    HoldAfter {
        packet_id: i32,
    },
    Fact(F),
}

fn client_state_after(state: ConnectionState, frame_id: i32) -> ConnectionState {
    match state {
        ConnectionState::Login if frame_id == ServerboundLoginAcknowledged::ID => {
            ConnectionState::Configuration
        }
        ConnectionState::Configuration if frame_id == ServerboundFinishConfiguration::ID => {
            ConnectionState::Game
        }
        ConnectionState::Game if frame_id == ServerboundConfigurationAcknowledged::ID => {
            ConnectionState::Configuration
        }
        other => other,
    }
}

impl<T: FrameTransform> RawConnection<T> {
    pub fn release(mut self: Box<Self>) {
        if let Some(writer) = self.release.take() {
            let _ = writer.send(self);
        }
    }

    fn hand_over(&mut self) -> HandOver {
        let mut sent = false;
        while let Some(batch) = self.queue.pop() {
            if self.outgoing.len() >= self.outgoing_capacity {
                self.queue.push_front(batch);
                return HandOver { sent, room: false };
            }
            if self.outgoing.try_send(Handed::Batch(batch)).is_err() {
                return HandOver { sent, room: false };
            }
            sent = true;
        }
        HandOver { sent, room: true }
    }
}

impl<T: FrameTransform> Drop for RawConnection<T> {
    fn drop(&mut self) {
        self.queue.close();
        while let Some(batch) = self.queue.pop() {
            let _ = self.outgoing.try_send(Handed::Batch(batch));
        }
        let _ = self.outgoing.try_send(Handed::Closed);
        self.signal.notify_one();
    }
}

impl<T: FrameTransform + Default> RawConnection<T> {
    #[cfg(not(target_family = "wasm"))]
    pub fn new_for_test_full(outgoing_capacity: usize) -> (Self, OutboundReceiver, InboundSender) {
        let (outgoing_tx, outgoing_rx) = flume::unbounded();
        let addr = SocketAddr::from(([127, 0, 0, 1], 0));
        let link = watch::Sender::<LinkState>::default();
        let budget = Inbound::FromClient.payload_budget();
        let (inbound, recv) = inbound::channel(128, budget, link.clone());
        let raw = RawConnection::<T> {
            outgoing: outgoing_tx,
            outgoing_capacity,
            release: None,
            recv,
            peer: Peer::Known(addr),
            profile: EndpointProfile::NATIVE,
            announced_compression: None,
            client_phase: WirePhase::Login,
            signal: Arc::new(Notify::new()),
            ends: Ends::default(),
            end: None,
            closes: false,
            inbound_switch: Some(flume::unbounded().0),
            play_switch: None,
            queue: WriterQueue::default(),
            link: link.subscribe(),
        };
        (
            raw,
            OutboundReceiver::new(outgoing_rx, EndReport::new(link, LinkSide::Writer)),
            inbound,
        )
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn with_profile(mut self, profile: &'static EndpointProfile) -> Self {
        self.profile = profile;
        self
    }
}

impl<T: FrameTransform> RawConnection<T> {
    pub fn send_written(&mut self) {
        self.queue.close();
        if self.send_unsent().sent {
            self.signal.notify_one();
        }
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn send_written_deferred(&mut self, wakes: &mut WriterWakes) {
        self.queue.close();
        self.flush_unsent_deferred(wakes);
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn flush_unsent_deferred(&mut self, wakes: &mut WriterWakes) {
        if self.send_unsent().sent {
            wakes.push(&self.signal);
        }
    }

    fn send_unsent(&mut self) -> HandOver {
        self.observe_writer();
        self.hand_over()
    }

    pub fn discard_unsent(&mut self) {
        self.queue.discard();
    }

    pub fn unsent_bytes(&self) -> usize {
        self.queue.closed_bytes()
    }

    #[must_use]
    pub fn traffic(&self) -> TrafficMeter {
        TrafficMeter::new(self.link.clone())
    }

    #[must_use]
    pub fn latency(&self) -> Option<Duration> {
        self.link.borrow().answer.map(|answer| answer.latency)
    }

    pub fn announce_compression(&mut self, threshold: CompressionThreshold) {
        let Some(switches) = &self.inbound_switch else {
            warn!("compression announced after login_finished; ignored");
            return;
        };
        if self.profile.switch_mode() == SwitchMode::Immediate {
            let _ = switches.try_send(InboundSwitch::Now(threshold));
        }
        self.writer(&mut FrameBuffers::default())
            .write_packet(&LoginCompression {
                threshold: VarInt(threshold.0),
            });
        self.announced_compression = Some(threshold);
        if self.profile.switch_mode() == SwitchMode::Immediate {
            self.queue.switch_compression(threshold);
        }
    }

    pub fn switch_cipher_outbound(&mut self, key: StreamKey) {
        self.queue.switch_cipher(key);
    }

    pub fn switch_cipher_inbound(&mut self, key: StreamKey) {
        self.send_inbound(InboundSwitch::Cipher(key));
    }

    pub fn switch_cipher_inbound_after(&mut self, packet_id: i32, key: StreamKey) {
        self.send_inbound(InboundSwitch::CipherAfter { packet_id, key });
    }

    pub fn hold_inbound_after(&mut self, packet_id: i32) {
        self.send_inbound(InboundSwitch::HoldAfter { packet_id });
    }

    fn send_inbound(&self, switch: InboundSwitch<T::InboundFact>) {
        let Some(switches) = &self.inbound_switch else {
            warn!("inbound switch requested after login_finished; ignored");
            return;
        };
        let _ = switches.try_send(switch);
    }

    pub fn finish_login(&mut self, profile: GameProfile<'_>, session_id: Uuid) {
        let switches = self.inbound_switch.take();
        self.play_switch = switches
            .as_ref()
            .filter(|_| self.queue.sends_inbound_facts())
            .cloned();
        match self.profile.switch_mode() {
            SwitchMode::Immediate => {
                self.writer(&mut FrameBuffers::default()).write_packet(
                    &login_26_3::ClientboundLoginFinished {
                        profile,
                        session_id,
                    },
                );
            }
            SwitchMode::Acknowledged => {
                let options =
                    OptionFlags::new().with_compression(self.announced_compression.is_some());
                self.writer(&mut FrameBuffers::default())
                    .write_packet(&ClientboundLoginFinished {
                        profile,
                        session_id,
                        options,
                    });
                if let Some(threshold) = self.announced_compression {
                    self.queue.switch_compression(threshold);
                    if let Some(switches) = switches {
                        let _ = switches.try_send(InboundSwitch::After {
                            packet_id: ServerboundLoginAcknowledged::ID,
                            threshold,
                        });
                    }
                }
            }
        }
    }

    pub fn login_acknowledged(&mut self) {
        if self.client_phase == WirePhase::Acknowledgement {
            self.client_phase = WirePhase::Configuration;
        }
        self.queue.login_acknowledged();
    }

    #[must_use]
    pub fn client_state(&self) -> Option<ConnectionState> {
        self.client_phase.state()
    }

    #[must_use]
    pub fn profile(&self) -> &'static EndpointProfile {
        self.profile
    }

    #[must_use]
    pub fn peer(&self) -> Peer {
        self.peer
    }

    pub fn set_peer(&mut self, peer: Peer) {
        self.peer = peer;
    }

    pub fn end(&mut self) -> Option<EndReason> {
        self.observe_writer();
        self.end
    }

    fn observe_writer(&mut self) {
        if self.end.is_some() {
            return;
        }
        self.end = self.ends().writer();
    }

    fn ends(&mut self) -> &Ends {
        if self.ends.is_open() && !matches!(self.link.has_changed(), Ok(false)) {
            self.ends = self.link.borrow_and_update().ends.clone();
        }
        &self.ends
    }

    #[must_use]
    pub fn peer_left(&mut self) -> bool {
        self.ends().reader().is_some_and(EndReason::socket_lost)
    }

    fn observe_reader(&mut self) {
        let Some(reason) = self.ends().reader() else {
            return;
        };
        if self.end.is_some() {
            return;
        }
        self.end = Some(reason);
        if self.closes && !reason.socket_lost() {
            let class = match reason {
                EndReason::Timeout | EndReason::UnexpectedKeepAlive => CloseClass::Timeout,
                _ => CloseClass::Protocol,
            };
            self.close(class);
        }
    }

    fn close(&mut self, class: CloseClass) {
        self.queue.end(class);
        if self.hand_over().sent {
            self.signal.notify_one();
        }
    }

    fn end_by(&mut self, reason: EndReason) -> SendError {
        warn!("the queue ends the session: {reason}");
        let reason = *self.end.get_or_insert(reason);
        self.close(CloseClass::Internal);
        SendError::Ended(reason)
    }

    fn open(&mut self) -> Result<(), SendError> {
        self.observe_writer();
        self.end
            .map_or(Ok(()), |reason| Err(SendError::Ended(reason)))
    }

    fn on_queue<R, E: Into<AppendError>>(
        &mut self,
        work: impl FnOnce(&mut WriterQueue<T>) -> Result<R, E>,
    ) -> Result<R, SendError> {
        let done = work(&mut self.queue);
        if let Some(fact) = self.queue.take_inbound_fact()
            && let Some(switches) = self.inbound_switch.as_ref().or(self.play_switch.as_ref())
        {
            let _ = switches.try_send(InboundSwitch::Fact(fact));
        }
        done.map_err(|error| match error.into() {
            AppendError::Encode(error) => error.into(),
            AppendError::Transform(fault) => self.end_by(EndReason::Transform(fault)),
        })
    }

    pub fn writer<'a>(&'a mut self, buffers: &'a mut FrameBuffers<T>) -> ConnectionWriter<'a, T> {
        ConnectionWriter {
            connection: self,
            buffers,
        }
    }

    pub fn append<P: Encode + Packet>(
        &mut self,
        pkt: &P,
        buffers: &mut FrameBuffers<T>,
    ) -> Result<(), SendError> {
        self.open()?;
        self.on_queue(|queue| queue.append(pkt, buffers))?;
        if P::SIDE == PacketSide::Clientbound {
            let ids = PhaseIds::untranslated(self.profile);
            self.client_phase = self.client_phase.after(P::ID, ids);
        }
        Ok(())
    }

    pub fn append_records(
        &mut self,
        records: Bytes,
        buffers: &mut FrameBuffers<T>,
    ) -> Result<usize, SendError> {
        self.open()?;
        self.on_queue(|queue| queue.append_records(records, buffers))
    }

    pub fn append_prepared(
        &mut self,
        prepare: impl FnOnce(
            &mut T,
            CompressionThreshold,
        ) -> Result<Option<Vec<PreparedPart>>, TransformFault>,
    ) -> Result<bool, SendError> {
        self.open()?;
        self.on_queue(|queue| queue.append_prepared(prepare))
    }

    pub fn append_deferred(
        &mut self,
        records: Bytes,
        blocks: &mut SharedBlocks<T>,
        buffers: &mut FrameBuffers<T>,
    ) -> Result<usize, SendError> {
        self.open()?;
        self.on_queue(|queue| queue.append_deferred(records, blocks, buffers))
    }

    pub fn append_deferred_with(
        &mut self,
        capacity: usize,
        write: impl FnOnce(&mut T, &mut BytesMut) -> Result<(), TransformFault>,
    ) -> Result<usize, SendError> {
        self.open()?;
        self.on_queue(|queue| queue.append_deferred_with(capacity, write))
    }

    #[must_use]
    pub fn records_form(&self) -> Option<T::SharedForm> {
        self.queue.records_form()
    }

    pub fn fence(&mut self) {
        self.queue.fence();
    }

    pub fn lend_transform(&mut self, loan: &mut TransformLoan<T>)
    where
        T: Default,
    {
        loan.begin(&mut self.queue);
    }

    pub fn end_loan(&mut self, loan: &mut TransformLoan<T>)
    where
        T: Default,
    {
        loan.end(&mut self.queue);
    }

    pub fn serve(&mut self, request: TransformRequest<'_, T>) {
        request.serve(&mut self.queue);
    }

    fn frame_target(&self, id: i32) -> Option<FrameTarget<T::SharedForm>> {
        Some(FrameTarget {
            form: self.queue.shared_form(id)?,
            compression: self.queue.compression(),
        })
    }

    pub fn add_shared_recipient(
        &self,
        packet: &Bytes,
        life: PacketLife,
        recipients: &mut Recipients<T>,
    ) -> bool {
        let target = packet_id(packet).and_then(|id| self.frame_target(id));
        let is_shared = target.is_some();
        if let Some(target) = target {
            recipients.add(packet, SharedShape::Packet, life, target);
        }
        is_shared
    }

    pub fn append_shared(
        &mut self,
        packet: &Bytes,
        frames: &SharedFrames<T>,
        buffers: &mut FrameBuffers<T>,
    ) -> Result<SharedAppend, SendError> {
        self.open()?;
        let target = packet_id(packet).and_then(|id| self.frame_target(id));
        if let Some(append) = self.reuse(packet, None, target, frames)? {
            return Ok(append);
        }
        self.on_queue(|queue| queue.append_unframed(packet, buffers))?;
        Ok(SharedAppend::Appended(FrameUse::Unframed))
    }

    fn sends_packed(target: &FrameTarget<T::SharedForm>, packet: &PackedPacket) -> bool {
        !T::translates(&target.form) && packet.serves(target.compression)
    }

    pub fn add_packed_recipient(
        &self,
        packet: &PackedPacket,
        recipients: &mut Recipients<T>,
    ) -> bool {
        let Some(target) = self.frame_target(packet.id()) else {
            return false;
        };
        if !Self::sends_packed(&target, packet) {
            let shape = SharedShape::Packed {
                packed_at: packet.packed_at(),
            };
            recipients.add(packet.bytes(), shape, PacketLife::Held, target);
        }
        true
    }

    pub fn append_packed(
        &mut self,
        packet: &PackedPacket,
        frames: &SharedFrames<T>,
        buffers: &mut FrameBuffers<T>,
        unpacker: &mut PacketUnpacker,
    ) -> Result<SharedAppend, SendError> {
        self.open()?;
        let target = self.frame_target(packet.id());
        if let Some(target) = &target
            && Self::sends_packed(target, packet)
        {
            self.queue.append_frame(packet.bytes().clone(), packet.id());
            return Ok(SharedAppend::Appended(FrameUse::Framed));
        }
        if let Some(append) = self.reuse(packet.bytes(), None, target, frames)? {
            return Ok(append);
        }
        let unpacked = packet
            .unpack(unpacker)
            .map_err(|error| self.end_by(EndReason::Frame(error)))?;
        self.on_queue(|queue| queue.append_packed(unpacked, buffers))?;
        Ok(SharedAppend::Appended(FrameUse::Unframed))
    }

    fn reuse(
        &mut self,
        source: &Bytes,
        head: Option<PacketHead>,
        target: Option<FrameTarget<T::SharedForm>>,
        frames: &SharedFrames<T>,
    ) -> Result<Option<SharedAppend>, SendError> {
        let state = target.and_then(|target| frames.find(source, &target));
        let made = match state {
            None | Some(FormState::Unmade | FormState::Ended(Err(NoFrame::Refused))) => {
                return Ok(None);
            }
            Some(FormState::Making) => return Ok(Some(SharedAppend::Waits)),
            Some(&FormState::Ended(Err(NoFrame::Failed(reason)))) => {
                return Err(self.end_by(reason));
            }
            Some(FormState::Ended(Ok(made))) => made,
        };
        match (made, head) {
            (MadeForm::Frames(found), _) => self.on_queue(|queue| {
                queue.add_tally(&found.change);
                queue.append_framed(found);
                Ok::<_, AppendError>(())
            })?,
            (MadeForm::Body(body), Some(head)) => {
                self.queue.append_shared_body(head, body.clone());
            }
            (MadeForm::Body(_), None) => return Ok(None),
        }
        Ok(Some(SharedAppend::Appended(FrameUse::Framed)))
    }

    fn run_target(&self, run: &[u8], subjects: Subjects) -> Option<FrameTarget<T::SharedForm>> {
        Some(FrameTarget {
            form: self.queue.run_form(run, subjects)?,
            compression: self.queue.compression(),
        })
    }

    pub fn add_run_recipient(
        &self,
        run: &Bytes,
        subjects: Subjects,
        life: PacketLife,
        recipients: &mut Recipients<T>,
    ) -> bool {
        let target = self.run_target(run, subjects);
        let is_shared = target.is_some();
        if let Some(target) = target {
            recipients.add(run, SharedShape::Run(subjects), life, target);
        }
        is_shared
    }

    pub fn append_run(
        &mut self,
        run: &Bytes,
        subjects: Subjects,
        frames: &SharedFrames<T>,
        buffers: &mut FrameBuffers<T>,
    ) -> Result<SharedAppend, SendError> {
        self.open()?;
        let target = self.run_target(run, subjects);
        if let Some(append) = self.reuse(run, None, target, frames)? {
            return Ok(append);
        }
        self.on_queue(|queue| queue.append_run(run.clone(), subjects, buffers))?;
        Ok(SharedAppend::Appended(FrameUse::Unframed))
    }

    fn headed_target(&self, id: i32, len: usize) -> Option<FrameTarget<T::SharedForm>> {
        if !self.queue.compression().compresses(len) {
            return None;
        }
        self.frame_target(id)
            .filter(|target| !T::translates(&target.form))
    }

    pub fn add_headed_recipient(
        &self,
        head: &PacketHead,
        body: &Bytes,
        life: PacketLife,
        recipients: &mut Recipients<T>,
    ) {
        let longest = body.len().saturating_add(PacketHead::MAX_BYTES);
        if let Some(target) = self.headed_target(head.id(), longest) {
            recipients.add(body, SharedShape::Body, life, target);
        }
    }

    pub fn append_headed(
        &mut self,
        head: PacketHead,
        body: &Bytes,
        frames: &SharedFrames<T>,
        buffers: &mut FrameBuffers<T>,
    ) -> Result<SharedAppend, SendError> {
        self.open()?;
        let len = head.bytes().len().saturating_add(body.len());
        let target = self.headed_target(head.id(), len);
        if let Some(append) = self.reuse(body, Some(head), target, frames)? {
            return Ok(append);
        }
        self.on_queue(|queue| queue.write_headed(&head, body, buffers))?;
        Ok(SharedAppend::Appended(FrameUse::Unframed))
    }

    #[must_use]
    pub fn has_input(&self) -> bool {
        self.recv.has_input()
    }

    pub fn reader_end(&mut self) -> Option<EndReason> {
        self.ends().reader()?;
        Some(self.end_of_reader())
    }

    fn end_of_reader(&mut self) -> EndReason {
        self.observe_reader();
        self.end().unwrap_or(EndReason::Internal)
    }

    pub fn try_recv(&mut self) -> Result<Option<ReceivedPacket>, EndReason> {
        match self.recv.try_recv() {
            Ok(packet) => Ok(Some(packet)),
            Err(flume::TryRecvError::Empty) => Ok(None),
            Err(flume::TryRecvError::Disconnected) => Err(self.end_of_reader()),
        }
    }

    pub fn flush(&mut self) -> Result<(), SendError> {
        self.queue.close();
        let handed = self.send_unsent();
        let closed = (!handed.sent || !handed.room) && self.outgoing.is_disconnected();
        if handed.sent {
            self.signal.notify_one();
        }
        if closed {
            self.observe_writer();
            return Err(SendError::Ended(self.end.unwrap_or(EndReason::Internal)));
        }
        Ok(())
    }
}

impl WritePacket for RawConnection {
    type Error = SendError;

    fn write_packet_fallible<P>(&mut self, packet: &P) -> Result<(), SendError>
    where
        P: Encode + Packet,
    {
        self.append(packet, &mut FrameBuffers::default())
    }
}

pub struct ConnectionWriter<'a, T: FrameTransform> {
    connection: &'a mut RawConnection<T>,
    buffers: &'a mut FrameBuffers<T>,
}

impl<T: FrameTransform> WritePacket for ConnectionWriter<'_, T> {
    type Error = SendError;

    fn write_packet_fallible<P>(&mut self, packet: &P) -> Result<(), SendError>
    where
        P: Encode + Packet,
    {
        self.connection.append(packet, self.buffers)
    }
}

#[cfg(test)]
#[cfg(not(target_family = "wasm"))]
mod tests {
    use super::*;
    use crate::DisconnectBodies;
    use crate::frame_jobs::FrameJobs;
    use crate::{CompressedFrame, FrameBody, FrameHook};
    use mcrs_minecraft_protocol::configuration;
    use mcrs_minecraft_protocol::frame::{
        FrameError, MAX_FRAME_BODY, PacketFrame, Subjects, TransformFault,
    };
    use mcrs_minecraft_protocol::login::{ClientboundLoginDisconnect, LoginCompression};
    use mcrs_minecraft_protocol::status::PingRequest;
    use mcrs_minecraft_protocol::status::StatusResponse;
    use mcrs_minecraft_protocol::{Bounded, VarInt, write_raw_record};
    use mcrs_minecraft_text::Text;
    use mcrs_minecraft_text::{ItemHover, RawText};
    use std::borrow::Cow;
    use std::future::Future;
    use std::task::Context;
    use std::task::Poll;
    use std::task::Waker;
    use std::time::Duration;

    #[derive(Clone, Default)]
    struct FrameStage;

    impl FrameTransform for FrameStage {
        type Buffers = ();
        type SharedForm = ();
        type Tally = ();

        type InboundFact = ();

        fn inbound(
            &mut self,
            _frame: &PacketFrame,
            _out: &mut Vec<PacketFrame>,
            (): &mut (),
        ) -> Result<Translated, TransformFault> {
            Ok(Translated::Unchanged)
        }

        fn outbound(
            &mut self,
            _packet: &[u8],
            _subjects: Subjects,
            _records: &mut BytesMut,
            (): &mut (),
        ) -> Result<Translated, TransformFault> {
            Ok(Translated::Unchanged)
        }

        fn frame(
            &mut self,
            _packet: &[u8],
            _records: &mut BytesMut,
            (): &mut (),
        ) -> Result<Translated, TransformFault> {
            Ok(Translated::Unchanged)
        }

        fn connection_packet<'a>(
            &'a mut self,
            _state: ConnectionState,
            native: &'a [u8],
            (): &'a mut (),
        ) -> &'a [u8] {
            native
        }
    }

    fn untranslated_frames<T: FrameTransform + Default>(
        recipients: &mut Recipients<T>,
        lender: &mut RawConnection<T>,
    ) -> SharedFrames<T> {
        let mut frames = SharedFrames::default();
        frames.count(recipients);
        let mut jobs = FrameJobs::default();
        for (forms, task) in jobs.start(&mut frames, 1, |_, request| lender.serve(request)) {
            forms.end(Some(task.run()), &mut frames);
        }
        frames
    }

    fn shared_append<T: FrameTransform + Default>() -> SharedAppend {
        let (mut raw, _outbound, _inbound) = RawConnection::<T>::new_for_test_full(8);
        let packet = Bytes::from_static(&[0x05, 1, 2, 3]);
        let mut recipients = Recipients::<T>::default();
        raw.add_shared_recipient(&packet, PacketLife::Dispatch, &mut recipients);
        raw.add_shared_recipient(&packet, PacketLife::Dispatch, &mut recipients);
        let frames = untranslated_frames(&mut recipients, &mut raw);
        raw.append_shared(&packet, &frames, &mut FrameBuffers::default())
            .unwrap()
    }

    #[test]
    fn a_shared_packet_reaches_the_frame_stage_of_a_transform_that_has_one() {
        assert_eq!(
            shared_append::<Identity>(),
            SharedAppend::Appended(FrameUse::Framed)
        );
        assert_eq!(
            shared_append::<FrameStage>(),
            SharedAppend::Appended(FrameUse::Unframed)
        );
    }

    #[derive(Debug, PartialEq)]
    struct Sent {
        wire: Vec<Vec<Bytes>>,
        sent_frames: Vec<u64>,
    }

    async fn sent_to_two(
        packets: &[Bytes],
        hook: Option<FrameHook>,
        as_run: Option<Subjects>,
    ) -> (Sent, Vec<SharedAppend>) {
        let mut connections = Vec::new();
        for _ in 0..2 {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let peer = tokio::net::TcpStream::connect(listener.local_addr().unwrap())
                .await
                .unwrap();
            let (stream, remote) = listener.accept().await.unwrap();
            let mut connection = PacketIo::new(stream).into_raw_connection(
                Peer::Known(remote),
                v26_3(),
                Inbound::FromClient,
                Identity,
                None,
                Framing { hook, start: None },
            );
            connection.announce_compression(CompressionThreshold(64));
            connections.push((connection, peer));
        }
        let mut recipients = Recipients::<Identity>::default();
        let mut buffers = FrameBuffers::default();
        let mut run = BytesMut::new();
        for packet in packets {
            write_raw_record(&mut run, packet).unwrap();
        }
        let run = run.freeze();
        for (connection, _) in &connections {
            if let Some(subjects) = as_run {
                connection.add_run_recipient(&run, subjects, PacketLife::Dispatch, &mut recipients);
            } else {
                for packet in packets {
                    connection.add_shared_recipient(packet, PacketLife::Dispatch, &mut recipients);
                }
            }
        }
        let frames = untranslated_frames(&mut recipients, &mut connections[0].0);
        let mut appends = Vec::new();
        let mut sent = Sent {
            wire: Vec::new(),
            sent_frames: Vec::new(),
        };
        for (connection, peer) in &mut connections {
            if let Some(subjects) = as_run {
                let append = connection.append_run(&run, subjects, &frames, &mut buffers);
                appends.push(append.unwrap());
            } else {
                for packet in packets {
                    let append = connection.append_shared(packet, &frames, &mut buffers);
                    appends.push(append.unwrap());
                }
            }
            connection.flush().unwrap();
            let mut wire = BytesMut::new();
            let mut received = Vec::new();
            for _ in 0..=packets.len() {
                received.push(next_frame(peer, &mut wire).await);
            }
            sent.wire.push(received);
            sent.sent_frames
                .push(connection.traffic().read().sent_frames);
        }
        (sent, appends)
    }

    #[test]
    fn a_shared_run_is_sent_as_its_packets_one_at_a_time() {
        fn id_first(frame: &CompressedFrame<'_>, body: &mut FrameBody) {
            body.var_int(frame.data_length);
            body.var_int(frame.id);
            body.stream();
        }
        let packets = |ids: [u8; 3]| {
            [(8, ids[0]), (300, ids[1]), (70, ids[2])].map(|(len, id)| {
                let mut packet = vec![7; len];
                packet[0] = id;
                Bytes::from(packet)
            })
        };
        let runs = [
            (packets([5, 5, 5]), Subjects::Any),
            (packets([5, 6, 7]), Subjects::Introduced),
        ];
        let hooks: [Option<FrameHook>; 2] = [None, Some(id_first)];
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            for (packets, subjects) in &runs {
                for hook in hooks {
                    let (alone, _) = sent_to_two(packets, hook, None).await;
                    let (run, appends) = sent_to_two(packets, hook, Some(*subjects)).await;
                    assert_eq!(run, alone, "{subjects:?}, hooked: {}", hook.is_some());
                    assert_eq!(appends, [SharedAppend::Appended(FrameUse::Framed); 2]);
                }
            }
        });
    }

    #[test]
    fn compressed_inbound_packets_wait_for_payload_budget_and_resume_in_order() {
        let threshold = CompressionThreshold(1);
        let mut encoder = PacketEncoder::new();
        for id in 1..=3 {
            let packet = vec![id; 3 * 1024 * 1024];
            encoder.append_encoded(&packet, threshold).unwrap();
        }
        let wire = encoder.take();
        let (_switch, switches) = flume::unbounded();
        let inbound = Inbound::FromClient;
        let (mut sender, mut receiver) = inbound::channel(
            inbound.capacity(),
            inbound.payload_budget(),
            watch::Sender::default(),
        );
        let mut source = &wire[..];
        let mut frames = plain_reader(threshold, switches);
        let mut reading = Box::pin(reader_loop(&mut source, &mut frames, &mut sender));
        let mut context = Context::from_waker(Waker::noop());

        for expected in 1..=3 {
            let progress = if expected < 3 {
                Poll::Pending
            } else {
                Poll::Ready(())
            };
            assert_eq!(reading.as_mut().poll(&mut context), progress);
            let packet = receiver.try_recv().unwrap();
            assert_eq!(packet.id, expected);
            assert_eq!(packet.payload.len(), 3 * 1024 * 1024 - 1);
            assert!(
                receiver.try_recv().is_err(),
                "only one large packet fits the client budget"
            );
        }
    }

    fn plain_reader(
        compression: CompressionThreshold,
        switches: flume::Receiver<InboundSwitch<()>>,
    ) -> FrameReader<Identity> {
        FrameReader {
            raw: BytesMut::new(),
            state: InboundState::new(compression, None, None),
            switches: Some(switches),
            transform: Identity,
            answers: None,
            link: watch::Sender::default(),
            uncounted: Received::default(),
            wake: None,
            last: None,
            sources: 0,
            held: None,
        }
    }

    #[test]
    fn a_reader_dropped_before_it_advances_counts_the_bytes_it_received() {
        let (_, switches) = flume::unbounded();
        let mut frames = plain_reader(CompressionThreshold(-1), switches);
        let meter = TrafficMeter::new(frames.link.subscribe());

        frames.receive(b"late");
        drop(frames);

        assert!(meter.is_final());
        assert_eq!(meter.read().received_bytes, 4);
    }

    fn plain_frame(id: u8, body: &[u8]) -> Vec<u8> {
        let mut packet = vec![id];
        packet.extend_from_slice(body);
        let mut encoder = PacketEncoder::new();
        encoder
            .append_encoded(&packet, CompressionThreshold(-1))
            .unwrap();
        encoder.take().to_vec()
    }

    fn sealed(key: &StreamKey, frames: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes = frames.concat();
        mcrs_minecraft_cipher::StreamEncryptor::new(key).encrypt(&mut bytes);
        bytes
    }

    fn test_key() -> StreamKey {
        StreamKey::new([3; 16], [5; 16])
    }

    #[test]
    fn a_cipher_switch_applies_to_bytes_the_reader_already_holds() {
        let key = test_key();
        let mut wire = plain_frame(1, b"plain");
        wire.extend(sealed(
            &key,
            &[plain_frame(2, b"second"), plain_frame(3, b"third")],
        ));
        let (switch, switches) = flume::unbounded();
        switch
            .send(InboundSwitch::CipherAfter { packet_id: 1, key })
            .unwrap();
        let inbound = Inbound::FromClient;
        let (mut sender, mut receiver) = inbound::channel(
            inbound.capacity(),
            inbound.payload_budget(),
            watch::Sender::default(),
        );
        let mut source = &wire[..];
        let mut frames = plain_reader(CompressionThreshold(-1), switches);
        let mut reading = Box::pin(reader_loop(&mut source, &mut frames, &mut sender));
        let mut context = Context::from_waker(Waker::noop());

        assert_eq!(reading.as_mut().poll(&mut context), Poll::Ready(()));
        for (id, body) in [(1, &b"plain"[..]), (2, b"second"), (3, b"third")] {
            let packet = receiver.try_recv().unwrap();
            assert_eq!((packet.id, &packet.payload[..]), (id, body));
        }
    }

    #[test]
    fn the_reader_holds_after_a_frame_until_the_key_arrives() {
        let key = test_key();
        let mut wire = plain_frame(1, b"key");
        wire.extend(sealed(&key, &[plain_frame(2, b"after")]));
        let (switch, switches) = flume::unbounded();
        switch
            .send(InboundSwitch::HoldAfter { packet_id: 1 })
            .unwrap();
        let inbound = Inbound::FromClient;
        let (mut sender, mut receiver) = inbound::channel(
            inbound.capacity(),
            inbound.payload_budget(),
            watch::Sender::default(),
        );
        let mut source = &wire[..];
        let mut frames = plain_reader(CompressionThreshold(-1), switches);
        let mut reading = Box::pin(reader_loop(&mut source, &mut frames, &mut sender));
        let mut context = Context::from_waker(Waker::noop());

        assert_eq!(reading.as_mut().poll(&mut context), Poll::Pending);
        assert_eq!(receiver.try_recv().unwrap().id, 1);
        assert!(receiver.try_recv().is_err(), "the reader holds");

        switch.send(InboundSwitch::Cipher(key)).unwrap();
        assert_eq!(reading.as_mut().poll(&mut context), Poll::Ready(()));
        let packet = receiver.try_recv().unwrap();
        assert_eq!((packet.id, &packet.payload[..]), (2, &b"after"[..]));
    }

    fn body_of<P: Encode>(packet: &P) -> Vec<u8> {
        let mut body = Vec::new();
        packet.encode(&mut body).unwrap();
        body
    }

    fn v26_3() -> &'static EndpointProfile {
        EndpointProfile::of(mcrs_minecraft_protocol::PROTOCOL_26_3).unwrap()
    }

    async fn loopback(profile: &'static EndpointProfile) -> (RawConnection, tokio::net::TcpStream) {
        loopback_with(profile, None).await
    }

    async fn loopback_with(
        profile: &'static EndpointProfile,
        own: Option<ConnectionPackets>,
    ) -> (RawConnection, tokio::net::TcpStream) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let peer = tokio::net::TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (stream, remote) = listener.accept().await.unwrap();
        (
            PacketIo::new(stream).into_raw_connection(
                Peer::Known(remote),
                profile,
                Inbound::FromClient,
                Identity,
                own,
                Framing::default(),
            ),
            peer,
        )
    }

    fn login_disconnect(class: CloseClass) -> ConnectionPackets {
        ConnectionPackets {
            disconnect: DisconnectBodies::default()
                .with(
                    class,
                    &ClientboundLoginDisconnect {
                        reason: Bounded("\"bad\""),
                    },
                )
                .unwrap(),
            keep_alive: KeepAliveSource::Application,
        }
    }

    async fn ended(connection: &mut RawConnection) -> EndReason {
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let _ = connection.try_recv();
                if let Some(reason) = connection.end() {
                    return reason;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap()
    }

    async fn frames_until_eof<S: AsyncRead + Unpin>(peer: &mut S) -> Vec<Bytes> {
        let mut wire = Vec::new();
        tokio::time::timeout(Duration::from_secs(10), peer.read_to_end(&mut wire))
            .await
            .unwrap()
            .unwrap();
        let mut wire = BytesMut::from(&wire[..]);
        let mut frames = Vec::new();
        while !wire.is_empty() {
            frames.push(mcrs_minecraft_protocol::frame::split_frame(&mut wire).unwrap());
        }
        frames
    }

    fn packet_id_of(frame: &Bytes) -> i32 {
        VarInt::decode(&mut &frame[..]).unwrap().0
    }

    fn record_of(length: usize) -> Bytes {
        let body = vec![0; length];
        let mut record = BytesMut::new();
        write_raw_record(&mut record, &body).unwrap();
        record.freeze()
    }

    fn steve() -> GameProfile<'static> {
        GameProfile {
            id: Uuid::nil(),
            username: Bounded("Steve"),
            properties: Cow::default(),
        }
    }

    #[test]
    fn an_oversize_frame_ends_the_session_by_budget_with_the_text_its_phase_allows() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let cases: [(&EndpointProfile, bool, i32); 2] = [
            (v26_3(), false, ClientboundLoginDisconnect::ID),
            (EndpointProfile::NATIVE, true, ClientboundLoginFinished::ID),
        ];
        for (profile, awaits_acknowledgement, last_id) in cases {
            runtime.block_on(async {
                let (mut connection, mut peer) =
                    loopback_with(profile, Some(login_disconnect(CloseClass::Internal))).await;
                if awaits_acknowledgement {
                    connection.finish_login(steve(), Uuid::nil());
                }
                connection
                    .append_records(record_of(MAX_FRAME_BODY + 1), &mut FrameBuffers::default())
                    .unwrap();
                connection.flush().unwrap();

                assert!(matches!(
                    ended(&mut connection).await,
                    EndReason::Budget(Budget::Output(FrameError::FrameTooLarge { .. }))
                ));
                let frames = frames_until_eof(&mut peer).await;
                assert_eq!(frames.len(), 1, "{profile:?}");
                assert_eq!(packet_id_of(&frames[0]), last_id, "{profile:?}");
            });
        }
    }

    #[test]
    fn flush_reports_closed_when_outgoing_receiver_is_gone() {
        let (mut raw, outbound, _inbound) = RawConnection::<Identity>::new_for_test_full(4);
        drop(outbound);
        assert!(raw.flush().is_err());

        let (mut raw, outbound, _inbound) = RawConnection::<Identity>::new_for_test_full(4);
        raw.write_packet_fallible(&PingRequest { payload: 1 })
            .unwrap();
        drop(outbound);
        assert!(raw.flush().is_err());
    }

    #[test]
    fn a_dead_socket_ends_the_session_by_io_and_not_by_budget() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let (mut connection, peer) =
                loopback_with(v26_3(), Some(login_disconnect(CloseClass::Protocol))).await;
            drop(peer);
            let reason = tokio::time::timeout(Duration::from_secs(10), async {
                loop {
                    if connection
                        .write_packet_fallible(&PingRequest { payload: 7 })
                        .is_ok()
                    {
                        let _ = connection.flush();
                    }
                    if let Some(reason) = connection.end() {
                        return reason;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .unwrap();
            assert!(matches!(reason, EndReason::Io(_)), "{reason:?}");
        });
    }

    #[test]
    fn a_malformed_inbound_frame_gets_the_disconnect_text_before_the_close() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let (mut connection, mut peer) =
                loopback_with(v26_3(), Some(login_disconnect(CloseClass::Protocol))).await;
            peer.write_all(&[0xFF; 6]).await.unwrap();

            assert!(matches!(ended(&mut connection).await, EndReason::Frame(_)));
            let frames = frames_until_eof(&mut peer).await;
            assert_eq!(frames.len(), 1);
            assert_eq!(packet_id_of(&frames[0]), ClientboundLoginDisconnect::ID);
        });
    }

    async fn next_frame<S: AsyncRead + Unpin>(peer: &mut S, wire: &mut BytesMut) -> Bytes {
        tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                match mcrs_minecraft_protocol::frame::split_frame(wire) {
                    Ok(frame) => return frame,
                    Err(error) if error.is_incomplete() => {
                        assert_ne!(peer.read_buf(wire).await.unwrap(), 0, "the peer closed");
                    }
                    Err(error) => panic!("{error}"),
                }
            }
        })
        .await
        .unwrap()
    }

    impl ByteStream for tokio::io::DuplexStream {
        type Reader = tokio::io::ReadHalf<Self>;
        type Writer = tokio::io::WriteHalf<Self>;

        fn split_stream(self) -> (Self::Reader, Self::Writer) {
            tokio::io::split(self)
        }
    }

    fn paused_runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .unwrap()
    }

    fn timed_out() -> configuration::ClientboundDisconnect<'static> {
        let mut nbt = Vec::new();
        Text::<ItemHover>::translate("disconnect.timeout", [])
            .encode(&mut nbt)
            .unwrap();
        configuration::ClientboundDisconnect {
            reason: RawText::decode(&mut nbt.as_slice()).unwrap().into_owned(),
        }
    }

    fn piped(
        capacity: usize,
        profile: &'static EndpointProfile,
        own: ConnectionPackets,
        start: Option<StartFraming<Identity>>,
    ) -> (RawConnection, tokio::io::DuplexStream) {
        let (stream, peer) = tokio::io::duplex(capacity);
        let connection = PacketIo::new(stream).into_raw_connection(
            Peer::Known(SocketAddr::from(([127, 0, 0, 1], 0))),
            profile,
            Inbound::FromClient,
            Identity,
            Some(own),
            Framing { hook: None, start },
        );
        (connection, peer)
    }

    fn beating(capacity: usize) -> (RawConnection, tokio::io::DuplexStream) {
        let own = ConnectionPackets {
            disconnect: DisconnectBodies::default()
                .with(CloseClass::Timeout, &timed_out())
                .unwrap(),
            keep_alive: KeepAliveSource::Connection,
        };
        piped(capacity, EndpointProfile::NATIVE, own, None)
    }

    #[test]
    fn an_answered_keep_alive_gives_the_round_trip_and_a_missed_one_closes_with_its_text() {
        paused_runtime().block_on(async {
            let (mut connection, mut peer) = beating(64 * 1024);
            connection.finish_login(steve(), Uuid::nil());
            connection.flush().unwrap();
            let mut wire = BytesMut::new();
            let finished = next_frame(&mut peer, &mut wire).await;
            assert_eq!(packet_id_of(&finished), ClientboundLoginFinished::ID);

            let plain = CompressionThreshold::default();
            let mut encoder = PacketEncoder::new();
            encoder
                .append_packet(&ServerboundLoginAcknowledged, plain)
                .unwrap();
            peer.write_all(&encoder.take()).await.unwrap();
            next_received(&mut connection).await;
            tokio::time::advance(Duration::from_secs(120)).await;
            connection.login_acknowledged();
            connection.flush().unwrap();

            let acknowledged = tokio::time::Instant::now();
            let challenge = next_frame(&mut peer, &mut wire).await;
            assert_eq!(acknowledged.elapsed().as_secs(), 15);
            let mut body = &challenge[..];
            let id = VarInt::decode(&mut body).unwrap().0;
            assert_eq!(id, configuration::ClientboundKeepAlive::ID);
            let configuration::ClientboundKeepAlive(keep_alive) =
                configuration::ClientboundKeepAlive::decode(&mut body).unwrap();
            assert_eq!(connection.latency(), None);
            encoder
                .append_packet(&configuration::ServerboundKeepAlive(keep_alive), plain)
                .unwrap();
            peer.write_all(&encoder.take()).await.unwrap();
            next_received(&mut connection).await;
            assert!(connection.latency().is_some());

            let missed = next_frame(&mut peer, &mut wire).await;
            assert_eq!(packet_id_of(&missed), id);
            let close = next_frame(&mut peer, &mut wire).await;
            assert_eq!(acknowledged.elapsed().as_secs(), 45);
            assert_eq!(
                packet_id_of(&close),
                configuration::ClientboundDisconnect::ID
            );
            assert_eq!(&close[1..], &body_of(&timed_out())[..]);
            assert_eq!(ended(&mut connection).await, EndReason::Timeout);
        });
    }

    #[test]
    fn a_peer_stays_only_while_it_takes_each_batch_in_time() {
        const BATCH: usize = 256 * 1024;
        let cases = [
            (BATCH / 20, None),
            (64, Some(EndReason::Stalled)),
            (0, Some(EndReason::Stalled)),
        ];
        for (bytes_each_second, expected) in cases {
            paused_runtime().block_on(async {
                let (mut connection, mut peer) = beating(64);
                for _ in 0..3 {
                    connection
                        .append_records(record_of(BATCH), &mut FrameBuffers::default())
                        .unwrap();
                    connection.flush().unwrap();
                }
                let mut taken = vec![0; bytes_each_second];
                for _ in 0..50 {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    if connection.end().is_some() {
                        break;
                    }
                    peer.read_exact(&mut taken).await.unwrap();
                }
                assert_eq!(connection.end(), expected, "{bytes_each_second}");
            });
        }
    }

    #[test]
    fn a_dropped_connection_releases_a_socket_that_takes_no_bytes() {
        paused_runtime().block_on(async {
            let (mut connection, mut peer) = beating(64);
            connection
                .append_records(record_of(256 * 1024), &mut FrameBuffers::default())
                .unwrap();
            connection.flush().unwrap();
            tokio::time::sleep(Duration::from_secs(1)).await;
            drop(connection);
            tokio::time::sleep(CLOSE_TIMEOUT + Duration::from_secs(1)).await;

            let mut rest = Vec::new();
            peer.read_to_end(&mut rest).await.unwrap();
            assert_eq!(rest.len(), 64);
        });
    }

    #[test]
    fn a_dropped_connection_writes_its_whole_queue_and_the_text_of_its_end() {
        paused_runtime().block_on(async {
            let (mut connection, mut peer) = beating(64);
            for _ in 0..3 * OUTBOUND_CHANNEL_CAPACITY {
                connection
                    .append_records(record_of(1024), &mut FrameBuffers::default())
                    .unwrap();
                connection.flush().unwrap();
            }
            assert!(connection.unsent_bytes() > 0, "the writer has no room");
            connection
                .append(&PingRequest { payload: 7 }, &mut FrameBuffers::default())
                .unwrap();
            drop(connection);

            let frames = frames_until_eof(&mut peer).await;
            assert_eq!(frames.len(), 3 * OUTBOUND_CHANNEL_CAPACITY + 1);
            assert_eq!(frames.last().map(packet_id_of), Some(PingRequest::ID));
        });
    }

    thread_local! {
        static HELD: (
            flume::Sender<FramingJob<Identity>>,
            flume::Receiver<FramingJob<Identity>>,
        ) = flume::unbounded();
    }

    fn hold(job: FramingJob<Identity>) -> Result<(), FramingJob<Identity>> {
        HELD.with(|(jobs, _)| jobs.try_send(job))
            .map_err(flume::TrySendError::into_inner)
    }

    async fn held() -> FramingJob<Identity> {
        let jobs = HELD.with(|(_, jobs)| jobs.clone());
        jobs.recv_async().await.unwrap()
    }

    fn pooled() -> (RawConnection, tokio::io::DuplexStream) {
        let own = login_disconnect(CloseClass::Protocol);
        let (mut connection, peer) = piped(64 * 1024, v26_3(), own, Some(hold));
        connection.announce_compression(CompressionThreshold(256));
        (connection, peer)
    }

    #[test]
    fn a_large_batch_framed_by_the_pool_keeps_its_place_between_small_ones() {
        let json = "a".repeat(POOLED_BATCH_BYTES);
        let large = StatusResponse { json: &json };
        let ready = Bytes::from(plain_frame(1, json.as_bytes()));
        let [first, last] = [1, 2].map(|payload| PingRequest { payload });
        let threshold = CompressionThreshold(256);
        paused_runtime().block_on(async {
            for key in [None, Some(test_key())] {
                let (mut connection, mut peer) = pooled();
                let mut expected = PacketEncoder::new();
                if let Some(key) = &key {
                    connection.switch_cipher_outbound(key.clone());
                }
                connection.write_packet_fallible(&first).unwrap();
                expected.append_packet(&first, threshold).unwrap();
                connection.flush().unwrap();
                if key.is_some() {
                    let frame = PreparedPart::Frame {
                        frame: ready.clone(),
                        id: 1,
                    };
                    connection
                        .append_prepared(|_, _| Ok(Some(vec![frame])))
                        .unwrap();
                    expected.append_framed(&ready);
                } else {
                    connection.write_packet_fallible(&large).unwrap();
                    expected.append_packet(&large, threshold).unwrap();
                }
                connection.flush().unwrap();
                connection.write_packet_fallible(&last).unwrap();
                expected.append_packet(&last, threshold).unwrap();
                connection.flush().unwrap();

                held().await.run();
                drop(connection);

                let mut wire = Vec::new();
                peer.read_to_end(&mut wire).await.unwrap();
                let expected = expected.take();
                let mut sent = wire.split_off(wire.len() - expected.len());
                if let Some(key) = &key {
                    StreamDecryptor::new(key).decrypt(&mut sent);
                }
                assert_eq!(sent, expected);
            }
        });
    }

    #[test]
    fn a_connection_released_during_a_framing_job_still_sends_its_closing_text() {
        paused_runtime().block_on(async {
            let (mut connection, mut peer) = pooled();
            connection
                .append_records(
                    record_of(2 * POOLED_BATCH_BYTES),
                    &mut FrameBuffers::default(),
                )
                .unwrap();
            connection.flush().unwrap();
            let job = held().await;
            connection.close(CloseClass::Protocol);
            Box::new(connection).release();
            tokio::time::sleep(Duration::from_secs(1)).await;
            job.run();

            let frames = frames_until_eof(&mut peer).await;
            assert_eq!(frames.len(), 3);
            let text = ClientboundLoginDisconnect {
                reason: Bounded("\"bad\""),
            };
            assert_eq!(&frames[2][2..], &body_of(&text)[..]);
        });
    }

    #[derive(Default)]
    struct QueueState(Option<std::sync::mpsc::Sender<std::thread::ThreadId>>);

    impl Drop for QueueState {
        fn drop(&mut self) {
            if let Some(dropped) = &self.0 {
                let _ = dropped.send(std::thread::current().id());
            }
        }
    }

    impl Clone for QueueState {
        fn clone(&self) -> Self {
            Self::default()
        }
    }

    impl FrameTransform for QueueState {
        type Buffers = ();
        type SharedForm = ();
        type Tally = ();

        type InboundFact = ();

        fn inbound(
            &mut self,
            _frame: &PacketFrame,
            _out: &mut Vec<PacketFrame>,
            (): &mut (),
        ) -> Result<Translated, TransformFault> {
            Ok(Translated::Unchanged)
        }

        fn outbound(
            &mut self,
            _packet: &[u8],
            _subjects: Subjects,
            _records: &mut BytesMut,
            (): &mut (),
        ) -> Result<Translated, TransformFault> {
            Ok(Translated::Unchanged)
        }

        fn frame(
            &mut self,
            _packet: &[u8],
            _records: &mut BytesMut,
            (): &mut (),
        ) -> Result<Translated, TransformFault> {
            Ok(Translated::Unchanged)
        }

        fn connection_packet<'a>(
            &'a mut self,
            _state: ConnectionState,
            native: &'a [u8],
            (): &'a mut (),
        ) -> &'a [u8] {
            native
        }
    }

    #[derive(Clone, Default)]
    struct Renamer {
        told: Option<i32>,
        renamed: Option<i32>,
    }

    impl FrameTransform for Renamer {
        type Buffers = ();
        type SharedForm = ();
        type Tally = ();

        type InboundFact = i32;

        fn inbound(
            &mut self,
            frame: &PacketFrame,
            out: &mut Vec<PacketFrame>,
            (): &mut (),
        ) -> Result<Translated, TransformFault> {
            let Some(id) = self.renamed else {
                return Ok(Translated::Unchanged);
            };
            out.push(PacketFrame {
                id,
                body: frame.body.clone(),
            });
            Ok(Translated::Written)
        }

        fn outbound(
            &mut self,
            packet: &[u8],
            _subjects: Subjects,
            _records: &mut BytesMut,
            (): &mut (),
        ) -> Result<Translated, TransformFault> {
            if packet.first().map(|&id| i32::from(id)) == Some(LoginCompression::ID) {
                self.told = Some(42);
            }
            Ok(Translated::Unchanged)
        }

        fn frame(
            &mut self,
            _packet: &[u8],
            _records: &mut BytesMut,
            (): &mut (),
        ) -> Result<Translated, TransformFault> {
            Ok(Translated::Unchanged)
        }

        fn sends_inbound_facts(&self) -> bool {
            true
        }

        fn take_inbound_fact(&mut self) -> Option<i32> {
            self.told.take()
        }

        fn apply_inbound_fact(&mut self, fact: i32) {
            self.renamed = Some(fact);
        }

        fn connection_packet<'a>(
            &'a mut self,
            _state: ConnectionState,
            native: &'a [u8],
            (): &'a mut (),
        ) -> &'a [u8] {
            native
        }
    }

    #[test]
    fn a_fact_reaches_the_reader_after_the_login_is_finished() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let mut peer = tokio::net::TcpStream::connect(listener.local_addr().unwrap())
                .await
                .unwrap();
            let (stream, remote) = listener.accept().await.unwrap();
            let mut connection = PacketIo::new(stream).into_raw_connection(
                Peer::Known(remote),
                v26_3(),
                Inbound::FromClient,
                Renamer::default(),
                None,
                Framing::default(),
            );
            connection.finish_login(steve(), Uuid::nil());
            connection
                .writer(&mut FrameBuffers::default())
                .write_packet(&LoginCompression {
                    threshold: VarInt(-1),
                });
            connection.flush().unwrap();

            peer.write_all(&plain_frame(1, b"after")).await.unwrap();
            let received = tokio::time::timeout(Duration::from_secs(10), async {
                loop {
                    if let Some(packet) = connection.try_recv().unwrap() {
                        return packet;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .unwrap();

            assert_eq!((received.id, &received.payload[..]), (42, &b"after"[..]));
        });
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum TestPeer {
        Reads,
        TakesNothing,
        Left,
    }

    #[test]
    fn a_released_connection_leaves_its_state_to_its_writer() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _entered = runtime.enter();
        for case in [TestPeer::Reads, TestPeer::TakesNothing, TestPeer::Left] {
            let (dropped, drops) = std::sync::mpsc::channel();
            let (stream, mut peer) = tokio::io::duplex(64);
            let mut connection = Box::new(PacketIo::new(stream).into_raw_connection(
                Peer::Known(SocketAddr::from(([127, 0, 0, 1], 0))),
                EndpointProfile::NATIVE,
                Inbound::FromClient,
                QueueState::default(),
                None,
                Framing::default(),
            ));
            connection
                .append_prepared(|state, _| {
                    state.0 = Some(dropped);
                    Ok(None)
                })
                .unwrap();
            if case == TestPeer::Left {
                peer = tokio::io::duplex(64).0;
            }
            let packets = 3 * OUTBOUND_CHANNEL_CAPACITY;
            for _ in 0..packets {
                let _ = connection.append_records(record_of(1024), &mut FrameBuffers::default());
                let _ = connection.flush();
            }
            if case == TestPeer::Left {
                let mut link = connection.link.clone();
                let ended = link.wait_for(|link| link.ends.writer().is_some());
                assert!(runtime.block_on(ended).is_ok());
            }

            connection.release();

            let thread = drops.recv_timeout(Duration::from_secs(10)).unwrap();
            assert_ne!(thread, std::thread::current().id(), "{case:?}");
            if case == TestPeer::Reads {
                let frames = runtime.block_on(frames_until_eof(&mut peer));
                assert_eq!(frames.len(), packets);
            }
        }
    }

    #[test]
    fn the_connection_knows_that_its_peer_left_before_it_reads_the_last_packet() {
        paused_runtime().block_on(async {
            let (mut connection, mut peer) = beating(64);
            assert!(!connection.peer_left());
            peer.write_all(&plain_frame(1, b"last")).await.unwrap();
            drop(peer);
            tokio::time::sleep(Duration::from_secs(1)).await;

            assert!(connection.peer_left());
            assert_eq!(connection.reader_end(), Some(EndReason::PeerClosed));
            assert_eq!(next_received(&mut connection).await.id, 1);
            assert_eq!(connection.try_recv().unwrap_err(), EndReason::PeerClosed);
        });
    }

    async fn next_received(connection: &mut RawConnection) -> ReceivedPacket {
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                if let Some(packet) = connection.try_recv().unwrap() {
                    return packet;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap()
    }

    #[test]
    fn outbound_frames_at_or_above_the_threshold_are_compressed_and_smaller_ones_plain() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let (mut connection, mut peer) = loopback(v26_3()).await;
            let json = "a".repeat(1000);
            let status = StatusResponse { json: &json };
            connection.announce_compression(CompressionThreshold(256));
            connection
                .write_packet_fallible(&PingRequest { payload: 7 })
                .unwrap();
            connection.write_packet_fallible(&status).unwrap();
            connection.flush().unwrap();

            let mut wire = BytesMut::new();
            let mut frames = Vec::new();
            for _ in 0..3 {
                frames.push(next_frame(&mut peer, &mut wire).await);
            }
            assert_eq!(packet_id_of(&frames[0]), LoginCompression::ID);
            assert_eq!(packet_id_of(&frames[1]), 0);
            let status_length = 1 + body_of(&status).len();
            assert_eq!(packet_id_of(&frames[2]) as usize, status_length);
            assert!(frames[2].len() < status_length);
        });
    }

    #[test]
    fn deferred_wake_delivers_batch_and_dropped_connection_closes_socket() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let mut wakes = WriterWakes::on_runtime(runtime.handle().clone());
        let (mut connection, mut peer) = runtime.block_on(loopback(v26_3()));
        let ping = PingRequest { payload: 7 };
        connection
            .append(&ping, &mut FrameBuffers::default())
            .unwrap();
        connection.send_written_deferred(&mut wakes);
        wakes.wake_all();
        let mut expected = PacketEncoder::new();
        expected
            .append_packet(&ping, CompressionThreshold::default())
            .unwrap();
        let expected = expected.take();

        runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(10), async {
                let mut frame = vec![0; expected.len()];
                peer.read_exact(&mut frame).await.unwrap();
                assert_eq!(frame, &expected[..]);
                drop(connection);
                let mut rest = Vec::new();
                peer.read_to_end(&mut rest).await.unwrap();
                assert!(rest.is_empty(), "nothing follows the one packet");
            })
            .await
            .unwrap();
        });
    }

    #[test]
    fn peer_sending_after_drop_reads_last_packet_then_clean_close() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let (mut connection, mut peer) = loopback(v26_3()).await;
            connection
                .write_packet_fallible(&PingRequest { payload: 7 })
                .unwrap();
            connection.flush().unwrap();
            drop(connection);
            tokio::time::sleep(Duration::from_millis(100)).await;

            peer.write_all(&[0; 64]).await.unwrap();
            tokio::time::sleep(Duration::from_millis(100)).await;

            let mut received = Vec::new();
            let result =
                tokio::time::timeout(Duration::from_secs(10), peer.read_to_end(&mut received))
                    .await
                    .unwrap();
            assert!(result.is_ok(), "{result:?}");
            assert!(
                !received.is_empty(),
                "the packet written before the drop arrives"
            );
        });
    }

    #[test]
    fn acked_login_reads_compressed_frames_after_login_acknowledged() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let (mut connection, mut peer) = loopback(EndpointProfile::NATIVE).await;
            connection.announce_compression(CompressionThreshold(256));
            connection.finish_login(steve(), Uuid::nil());
            let json = "a".repeat(1000);
            let status = StatusResponse { json: &json };

            let mut enc = PacketEncoder::new();
            enc.append_packet(
                &ServerboundLoginAcknowledged,
                CompressionThreshold::default(),
            )
            .unwrap();
            enc.append_packet(&status, CompressionThreshold(256))
                .unwrap();
            peer.write_all(&enc.take()).await.unwrap();

            let first = next_received(&mut connection).await;
            assert_eq!(first.id, ServerboundLoginAcknowledged::ID);
            let second = next_received(&mut connection).await;
            assert_eq!(
                (second.id, &second.payload[..]),
                (StatusResponse::ID, &body_of(&status)[..])
            );
        });
    }

    #[test]
    fn acked_login_compresses_frames_after_login_finished() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let (mut connection, mut peer) = loopback(EndpointProfile::NATIVE).await;
            connection.announce_compression(CompressionThreshold(256));
            connection.finish_login(steve(), Uuid::nil());
            connection
                .append(&PingRequest { payload: 7 }, &mut FrameBuffers::default())
                .unwrap();
            connection.flush().unwrap();

            let mut wire = BytesMut::new();
            let mut frames = Vec::new();
            for _ in 0..3 {
                frames.push(next_frame(&mut peer, &mut wire).await);
            }
            assert_eq!(
                packet_id_of(&frames[2]),
                0,
                "a small frame in the compressed format, with no data length"
            );
        });
    }

    #[test]
    fn the_reader_checks_moves_only_in_the_play_state() {
        let move_player_pos = mcrs_minecraft_protocol::table::row_of(
            mcrs_minecraft_protocol::table::game_serverbound::NAMES,
            "move_player_pos",
        )
        .unwrap();
        let not_finite: Vec<u8> = [f64::NAN, 0.0, 0.0]
            .iter()
            .flat_map(|value| value.to_be_bytes())
            .chain([0])
            .collect();
        let frame = |id: i32, body: &[u8]| {
            let mut frame = vec![u8::try_from(body.len() + 1).unwrap(), id as u8];
            frame.extend_from_slice(body);
            frame
        };
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let (mut connection, mut peer) = loopback(v26_3()).await;
            connection.finish_login(steve(), Uuid::nil());
            let wire = [
                frame(ServerboundLoginAcknowledged::ID, &[]),
                frame(move_player_pos, &not_finite),
                frame(ServerboundFinishConfiguration::ID, &[]),
                frame(move_player_pos, &not_finite),
                frame(ServerboundConfigurationAcknowledged::ID, &[]),
                frame(move_player_pos, &not_finite),
            ]
            .concat();
            peer.write_all(&wire).await.unwrap();

            let mut verdicts = Vec::new();
            for _ in 0..6 {
                verdicts.push(next_received(&mut connection).await.verdict);
            }
            let refused = Some(Verdict::Disconnect(
                mcrs_minecraft_move_validate::Disconnect::InvalidPlayerMovement,
            ));
            assert_eq!(verdicts[..4], [None, None, None, refused]);
            assert_eq!(verdicts[4..], [Some(Verdict::Forward), None]);
        });
    }
}
