use crate::inbound;
use crate::inbound::InboundReceiver;
use crate::inbound::InboundSender;
use crate::keep_alive::{Answer, AnswerCheck, Beat, Heartbeat, STALLED_WRITE, heartbeat};
#[cfg(not(target_family = "wasm"))]
use crate::outbound::OutboundReceiver;
use crate::outbound::{
    AppendError, FrameWriter, OutboundBatch, PhaseIds, Stop, WirePhase, WriterQueue,
};
use crate::packet_io_error::PacketIoError;
use crate::session_end::{ConnectionPackets, EndReason, KeepAliveSource, SendError, WriterReport};
use crate::shared_frames::{SharedAppend, SharedFrames};
use crate::writer_signal::WriterSignal;
#[cfg(not(target_family = "wasm"))]
use crate::writer_wakes::WriterWakes;
use crate::{Instant, ReceivedPacket};
use bytes::{Bytes, BytesMut};
use mcrs_minecraft_cipher::{StreamDecryptor, StreamEncryptor, StreamKey};
use mcrs_minecraft_key_exchange::StreamKeyPair;
use mcrs_minecraft_move_validate::{Verdict, check_serverbound};
use mcrs_minecraft_protocol::configuration::ServerboundFinishConfiguration;
use mcrs_minecraft_protocol::frame::{
    Budget, CloseClass, FrameTransform, Identity, MAX_SOURCES_WITHOUT_OUTPUT, Translated,
};
use mcrs_minecraft_protocol::game::ServerboundConfigurationAcknowledged;
use mcrs_minecraft_protocol::login::GameProfile;
use mcrs_minecraft_protocol::login::ServerboundLoginAcknowledged;
use mcrs_minecraft_protocol::login::{ClientboundLoginFinished, LoginCompression, OptionFlags};
use mcrs_minecraft_protocol::login_26_3;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{
    CompressionThreshold, ConnectionState, Context as _, Decode, Encode, Packet, PacketDecoder,
    PacketEncoder, PacketError, PacketSide, VarInt, WritePacket,
};
use mcrs_minecraft_protocol::{EndpointProfile, SwitchMode};
use std::collections::VecDeque;
use std::io;
use std::io::ErrorKind;
use std::mem;
use std::net::SocketAddr;
#[cfg(not(target_family = "wasm"))]
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufWriter};
use tokio::sync::mpsc::error::{TryRecvError, TrySendError};
use tokio::sync::{mpsc, oneshot, watch};
use tracing::warn;

#[cfg(not(target_family = "wasm"))]
pub trait MaybeSend: Send {}
#[cfg(not(target_family = "wasm"))]
impl<T: Send> MaybeSend for T {}
#[cfg(target_family = "wasm")]
pub trait MaybeSend {}
#[cfg(target_family = "wasm")]
impl<T> MaybeSend for T {}

#[cfg(not(target_family = "wasm"))]
const CLOSE_TIMEOUT: Duration = Duration::from_secs(30);

const HAS_TIMER: bool = cfg!(not(target_family = "wasm"));

pub trait ByteStream: AsyncRead + AsyncWrite + Unpin + MaybeSend + 'static {
    type Reader: AsyncRead + Unpin + MaybeSend + 'static;
    type Writer: AsyncWrite + Unpin + MaybeSend + 'static;

    fn split_stream(self) -> (Self::Reader, Self::Writer);
}

#[cfg(not(target_family = "wasm"))]
impl ByteStream for tokio::net::TcpStream {
    type Reader = tokio::net::tcp::OwnedReadHalf;
    type Writer = tokio::net::tcp::OwnedWriteHalf;

    fn split_stream(self) -> (Self::Reader, Self::Writer) {
        self.into_split()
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
}

const READ_BUF_SIZE: usize = 4096;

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
        }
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
        let mut bytes = self.enc.take();
        if let Some(cipher) = &mut self.outbound_cipher {
            cipher.encrypt(&mut bytes);
        }
        self.stream.write_all(&bytes).await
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
        remote_addr: SocketAddr,
        profile: &'static EndpointProfile,
        inbound: Inbound,
        transform: T,
        own: Option<ConnectionPackets>,
    ) -> RawConnection<T>
    where
        S: ByteStream,
    {
        let (incoming_sender, incoming_receiver) =
            inbound::channel(inbound.capacity(), inbound.payload_budget());
        let (outgoing_sender, outgoing_receiver) =
            mpsc::channel::<OutboundBatch>(OUTBOUND_CHANNEL_CAPACITY);
        let (rest_sender, rest) = oneshot::channel();
        let signal = Arc::new(WriterSignal::default());
        let from_client = inbound == Inbound::FromClient;

        let queue = WriterQueue::new(self.outbound, transform.clone());
        let (report_sender, report) = watch::channel(WriterReport::default());
        let (end_sender, reader_end) = oneshot::channel();
        let (reader, writer) = self.stream.split_stream();
        let (inbound_switch, switches) = mpsc::unbounded_channel();
        if let Some(cipher) = self.inbound_cipher {
            let _ = inbound_switch.send(InboundSwitch::Resume(Box::new(cipher)));
        }
        let (answer_sender, answer) = watch::channel(None);
        let beats = own
            .as_ref()
            .is_some_and(|own| own.keep_alive == KeepAliveSource::Connection)
            && HAS_TIMER;
        let (heartbeat, answers) = beats
            .then(|| heartbeat(answer_sender, incoming_sender.full()))
            .unzip();
        let writer = WriterTask {
            batches: Batches {
                queued: outgoing_receiver,
                rest,
                left: VecDeque::new(),
            },
            writer: PacedWriter {
                sink: BufWriter::with_capacity(64 * 1024, writer),
                stall: (from_client && HAS_TIMER).then_some(STALLED_WRITE),
            },
            frames: FrameWriter::new(self.enc, self.outbound, transform.clone())
                .with_cipher(self.outbound_cipher)
                .with_disconnect(own.map(|own| own.disconnect), profile),
            signal: Arc::clone(&signal),
            heartbeat,
        };

        let frames = FrameReader {
            dec: self.dec,
            compression: self.inbound,
            switches,
            transform,
            state: from_client.then_some(ConnectionState::Login),
            answers,
        };
        #[cfg(not(target_family = "wasm"))]
        {
            tokio::spawn(read_until_closed(
                reader,
                frames,
                incoming_sender,
                end_sender,
            ));
            tokio::spawn(write_until_closed(writer, report_sender));
        }
        #[cfg(target_family = "wasm")]
        {
            wasm_bindgen_futures::spawn_local(reader_loop(
                reader,
                frames,
                incoming_sender,
                end_sender,
            ));
            wasm_bindgen_futures::spawn_local(async move {
                writer_loop(writer, &report_sender).await;
            });
        }

        RawConnection {
            outgoing: outgoing_sender,
            rest: Some(rest_sender),
            recv: incoming_receiver,
            remote_addr,
            profile,
            announced_compression: None,
            client_phase: WirePhase::Login,
            signal,
            report,
            reader_end,
            end: None,
            closes: from_client,
            inbound_switch: Some(inbound_switch),
            play_switch: None,
            queue,
            answer,
        }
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
    decode_whole(body, P::NAME)
}

pub(crate) fn decode_whole<'a, T: Decode<'a>>(
    body: &'a [u8],
    packet: &'static str,
) -> mcrs_minecraft_protocol::Result<T> {
    let mut rest = body;
    T::decode(&mut rest)
        .and_then(|value| match rest.len() {
            0 => Ok(value),
            left => Err(mcrs_minecraft_protocol::ErrorKind::TrailingBytes(left).into()),
        })
        .with_context(|| format!("reading {packet}"))
}

struct FrameReader<T> {
    dec: PacketDecoder,
    compression: CompressionThreshold,
    switches: mpsc::UnboundedReceiver<InboundSwitch>,
    transform: T,
    state: Option<ConnectionState>,
    answers: Option<AnswerCheck>,
}

#[cfg(not(target_family = "wasm"))]
async fn read_until_closed<R: AsyncRead + Unpin, T: FrameTransform>(
    mut reader: R,
    frames: FrameReader<T>,
    incoming_sender: InboundSender,
    end: oneshot::Sender<EndReason>,
) {
    let connection = incoming_sender.packets.clone();
    tokio::select! {
        () = reader_loop(&mut reader, frames, incoming_sender, end) => {}
        () = connection.closed() => {}
    }
    drop(connection);
    let drain = async {
        let mut scratch = [0; READ_BUF_SIZE];
        while matches!(reader.read(&mut scratch).await, Ok(n) if n != 0) {}
    };
    if tokio::time::timeout(CLOSE_TIMEOUT, drain).await.is_err() {
        tracing::debug!(
            "the peer kept sending after the connection closed; the read side was dropped"
        );
    }
}

async fn reader_loop<R: AsyncRead + Unpin, T: FrameTransform>(
    reader: R,
    frames: FrameReader<T>,
    mut incoming_sender: InboundSender,
    end: oneshot::Sender<EndReason>,
) {
    let reason = read_frames(reader, frames, &mut incoming_sender).await;
    if !matches!(reason, EndReason::PeerClosed) {
        warn!("the reader ends the session: {reason}");
    }
    let _ = end.send(reason);
}

async fn read_frames<R: AsyncRead + Unpin, T: FrameTransform>(
    mut reader: R,
    frames: FrameReader<T>,
    incoming_sender: &mut InboundSender,
) -> EndReason {
    let FrameReader {
        mut dec,
        compression,
        switches,
        mut transform,
        state: client_state,
        answers,
    } = frames;
    let mut switches = Some(switches);
    let mut raw = BytesMut::new();
    let mut state = InboundState::new(compression, client_state);
    let mut last: Option<Instant> = None;
    let mut translated = Vec::new();
    let mut sources = 0u32;
    loop {
        if let Err(reason) = state.sync(&mut switches, &mut raw, &mut transform).await {
            return reason;
        }
        let frame = match dec.try_next_packet(state.compression) {
            Ok(Some(frame)) => frame,
            Ok(None) => {
                if let Some(end) = frame_end(&raw) {
                    dec.queue_bytes(raw.split_to(end));
                    continue;
                }
                raw.reserve(READ_BUF_SIZE);
                let start = raw.len();
                match reader.read_buf(&mut raw).await {
                    Ok(0) => return EndReason::PeerClosed,
                    Ok(_) => state.decrypt_from(&mut raw, start),
                    Err(error) => return EndReason::Io(error.kind()),
                }
                continue;
            }
            Err(error) => return EndReason::Frame(error),
        };
        sources = sources.saturating_add(1);
        match transform.inbound(&frame, &mut translated) {
            Ok(Translated::Unchanged) => translated.push(frame),
            Ok(Translated::Written) if translated.is_empty() => {
                if sources > MAX_SOURCES_WITHOUT_OUTPUT {
                    return EndReason::Budget(Budget::Sources { count: sources });
                }
                continue;
            }
            Ok(Translated::Written) => {}
            Err(fault) => return EndReason::Transform(fault),
        }
        for frame in translated.drain(..) {
            state.frame_done(frame.id, &mut raw);
            let now = Instant::now();
            let timestamp = last
                .and_then(|last| last.checked_add(Duration::from_nanos(1)))
                .map_or(now, |next| next.max(now));
            last = Some(timestamp);
            if let (Some(answers), Some(client_state)) = (&answers, state.client_state)
                && let Err(reason) =
                    answers.received(client_state, frame.id, &frame.body, timestamp)
            {
                return reason;
            }
            let verdict = state.judge(frame.id, &frame.body);
            let packet = ReceivedPacket {
                timestamp,
                id: frame.id,
                payload: frame.body,
                verdict,
                sources: mem::take(&mut sources),
            };
            if incoming_sender.send(packet).await.is_err() {
                return EndReason::Internal;
            }
        }
    }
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
    checks_moves: bool,
    cipher: Option<StreamDecryptor>,
    cipher_after: Option<(i32, StreamKey)>,
    hold_after: Option<i32>,
    held: bool,
}

impl InboundState {
    fn new(compression: CompressionThreshold, client_state: Option<ConnectionState>) -> Self {
        Self {
            compression,
            compression_after: None,
            client_state,
            checks_moves: false,
            cipher: None,
            cipher_after: None,
            hold_after: None,
            held: false,
        }
    }

    async fn sync<T: FrameTransform>(
        &mut self,
        switches: &mut Option<mpsc::UnboundedReceiver<InboundSwitch>>,
        raw: &mut BytesMut,
        transform: &mut T,
    ) -> Result<(), EndReason> {
        loop {
            let Some(receiver) = switches else {
                return if self.held {
                    Err(EndReason::Internal)
                } else {
                    Ok(())
                };
            };
            let message = if self.held {
                receiver.recv().await
            } else {
                match receiver.try_recv() {
                    Ok(message) => Some(message),
                    Err(mpsc::error::TryRecvError::Empty) => return Ok(()),
                    Err(mpsc::error::TryRecvError::Disconnected) => {
                        *switches = None;
                        continue;
                    }
                }
            };
            let Some(message) = message else {
                return Err(EndReason::Internal);
            };
            self.apply(message, raw, transform)?;
        }
    }

    fn apply<T: FrameTransform>(
        &mut self,
        switch: InboundSwitch,
        raw: &mut BytesMut,
        transform: &mut T,
    ) -> Result<(), EndReason> {
        match switch {
            InboundSwitch::Now(threshold) => self.compression = threshold,
            InboundSwitch::After {
                packet_id,
                threshold,
            } => self.compression_after = Some((packet_id, threshold)),
            InboundSwitch::CheckPlay => self.checks_moves = true,
            InboundSwitch::Cipher(key) => self.start_cipher(&key, raw),
            InboundSwitch::Resume(cipher) => self.cipher = Some(*cipher),
            InboundSwitch::CipherAfter { packet_id, key } => {
                self.cipher_after = Some((packet_id, key));
            }
            InboundSwitch::HoldAfter { packet_id } => self.hold_after = Some(packet_id),
            InboundSwitch::Fact(fact) => transform
                .apply_inbound_fact(&fact)
                .map_err(EndReason::Transform)?,
        }
        Ok(())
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
        let checked = self.checks_moves && self.client_state == Some(ConnectionState::Game);
        let verdict = checked.then(|| check_serverbound(frame_id, body));
        self.client_state = self
            .client_state
            .map(|state| client_state_after(state, frame_id));
        verdict
    }

    fn start_cipher(&mut self, key: &StreamKey, raw: &mut BytesMut) {
        self.held = false;
        if self.cipher.is_some() {
            return;
        }
        let mut cipher = StreamDecryptor::new(key);
        cipher.decrypt(raw);
        self.cipher = Some(cipher);
    }

    fn decrypt_from(&mut self, raw: &mut BytesMut, start: usize) {
        if let (Some(cipher), Some(tail)) = (&mut self.cipher, raw.get_mut(start..)) {
            cipher.decrypt(tail);
        }
    }
}

struct Batches {
    queued: mpsc::Receiver<OutboundBatch>,
    rest: oneshot::Receiver<VecDeque<OutboundBatch>>,
    left: VecDeque<OutboundBatch>,
}

impl Batches {
    fn next(&mut self, closed: bool) -> Result<OutboundBatch, TryRecvError> {
        if let Some(batch) = self.left.pop_front() {
            return Ok(batch);
        }
        match self.queued.try_recv() {
            Ok(batch) => Ok(batch),
            Err(TryRecvError::Empty) if !closed => Err(TryRecvError::Empty),
            Err(_) => {
                self.left = self.rest.try_recv().unwrap_or_default();
                self.left.pop_front().ok_or(TryRecvError::Disconnected)
            }
        }
    }
}

struct WriterTask<W, T> {
    batches: Batches,
    writer: PacedWriter<W>,
    frames: FrameWriter<T>,
    signal: Arc<WriterSignal>,
    heartbeat: Option<Heartbeat>,
}

#[cfg(not(target_family = "wasm"))]
async fn write_until_closed<W: AsyncWrite + Unpin, T: FrameTransform>(
    task: WriterTask<W, T>,
    report: watch::Sender<WriterReport>,
) {
    let mut writing = pin!(writer_loop(task, &report));
    tokio::select! {
        () = &mut writing => return,
        () = report.closed() => {}
    }
    if tokio::time::timeout(CLOSE_TIMEOUT, writing).await.is_err() {
        tracing::debug!(
            "the peer did not take its last packets after the connection closed; they were dropped"
        );
    }
}

async fn writer_loop<W: AsyncWrite + Unpin, T: FrameTransform>(
    task: WriterTask<W, T>,
    report: &watch::Sender<WriterReport>,
) {
    let WriterTask {
        mut batches,
        mut writer,
        mut frames,
        signal,
        mut heartbeat,
    } = task;
    let mut chunks = Vec::new();
    let mut idle = false;
    let end = loop {
        if let (Some(heartbeat), Some(phase)) = (&mut heartbeat, frames.phase()) {
            heartbeat.follow(phase);
        }
        let beat = next_beat(heartbeat.as_mut(), &signal, idle).await;
        let closed = signal.is_closed();
        if let Some(heartbeat) = &mut heartbeat
            && beat != Beat::Wait
        {
            if let Err(reason) = writer.flush().await {
                break Some(reason);
            }
            let stop = if beat == Beat::Challenge {
                frames.challenge(heartbeat.challenge(), &mut chunks)
            } else {
                Some(frames.time_out(&mut chunks))
            };
            report.send_replace(frames.report(0));
            let written = writer.write(&mut chunks).await;
            match (stop, written) {
                (Some(Stop::Ended(reason)), _) | (_, Err(reason)) => break Some(reason),
                (_, Ok(())) => {}
            }
            if let Err(reason) = writer.flush().await {
                break Some(reason);
            }
        }
        idle = false;
        match batches.next(closed) {
            Ok(batch) => {
                let stop = frames.frame_into(batch, &mut chunks);
                let held = chunks.iter().map(Bytes::len).sum();
                let ended = match &stop {
                    Some(Stop::Ended(reason)) => Some(*reason),
                    _ => None,
                };
                report.send_replace(WriterReport {
                    end: ended,
                    ..frames.report(held)
                });
                let written = writer.write(&mut chunks).await;
                match (stop, written) {
                    (Some(Stop::Ended(reason)), _) | (_, Err(reason)) => break Some(reason),
                    (Some(Stop::Closed), Ok(())) => break None,
                    (None, Ok(())) => {}
                }
                report.send_replace(frames.report(0));
            }
            Err(TryRecvError::Empty) => {
                if let Err(reason) = writer.flush().await {
                    break Some(reason);
                }
                idle = true;
            }
            Err(TryRecvError::Disconnected) => break None,
        }
    };
    drop(batches);
    let last = frames.report(0);
    let publish = |end: Option<EndReason>| {
        report.send_replace(WriterReport { end, ..last });
    };
    if end.is_some() {
        publish(end);
    }
    if end.is_some_and(EndReason::socket_lost) {
        return;
    }
    publish(end.or(writer.shutdown().await.err()));
}

async fn next_beat(heartbeat: Option<&mut Heartbeat>, signal: &WriterSignal, idle: bool) -> Beat {
    let work = async {
        if idle {
            signal.woken().await;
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
    sink: BufWriter<W>,
    stall: Option<Duration>,
}

impl<W: AsyncWrite + Unpin> PacedWriter<W> {
    async fn write(&mut self, chunks: &mut Vec<Bytes>) -> Result<(), EndReason> {
        let Self { sink, stall } = self;
        in_time(*stall, async {
            for mut chunk in chunks.drain(..) {
                sink.write_all_buf(&mut chunk).await?;
            }
            Ok(())
        })
        .await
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

pub struct RawConnection<T = Identity> {
    outgoing: mpsc::Sender<OutboundBatch>,
    rest: Option<oneshot::Sender<VecDeque<OutboundBatch>>>,
    recv: InboundReceiver,
    pub remote_addr: SocketAddr,
    profile: &'static EndpointProfile,
    announced_compression: Option<CompressionThreshold>,
    client_phase: WirePhase,
    queue: WriterQueue<T>,
    signal: Arc<WriterSignal>,
    report: watch::Receiver<WriterReport>,
    reader_end: oneshot::Receiver<EndReason>,
    end: Option<EndReason>,
    closes: bool,
    inbound_switch: Option<mpsc::UnboundedSender<InboundSwitch>>,
    play_switch: Option<mpsc::UnboundedSender<InboundSwitch>>,
    answer: watch::Receiver<Option<Answer>>,
}

struct HandOver {
    sent: bool,
    room: bool,
}

enum InboundSwitch {
    Now(CompressionThreshold),
    After {
        packet_id: i32,
        threshold: CompressionThreshold,
    },
    CheckPlay,
    Cipher(StreamKey),
    Resume(Box<StreamDecryptor>),
    CipherAfter {
        packet_id: i32,
        key: StreamKey,
    },
    HoldAfter {
        packet_id: i32,
    },
    Fact(Bytes),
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

impl<T> RawConnection<T> {
    fn hand_over(&mut self) -> HandOver {
        let mut sent = false;
        while let Some(batch) = self.queue.pop() {
            match self.outgoing.try_send(batch) {
                Ok(()) => sent = true,
                Err(TrySendError::Full(batch)) => {
                    self.queue.push_front(batch);
                    return HandOver { sent, room: false };
                }
                Err(TrySendError::Closed(_)) => return HandOver { sent, room: false },
            }
        }
        HandOver { sent, room: true }
    }
}

impl<T> Drop for RawConnection<T> {
    fn drop(&mut self) {
        self.queue.close();
        if !self.hand_over().room
            && let Some(rest) = self.rest.take()
        {
            let _ = rest.send(self.queue.take_rest());
        }
        self.signal.close();
    }
}

impl<T: FrameTransform + Default> RawConnection<T> {
    #[cfg(not(target_family = "wasm"))]
    pub fn new_for_test_full(
        outgoing_capacity: usize,
    ) -> (Self, OutboundReceiver, mpsc::Sender<ReceivedPacket>) {
        let (outgoing_tx, outgoing_rx) = mpsc::channel::<OutboundBatch>(outgoing_capacity);
        let (inbound_tx, inbound_rx) = mpsc::channel::<ReceivedPacket>(128);
        let addr = SocketAddr::from(([127, 0, 0, 1], 0));
        let (report_sender, report) = watch::channel(WriterReport::default());
        let raw = RawConnection::<T> {
            outgoing: outgoing_tx,
            rest: None,
            recv: InboundReceiver::from_packets(inbound_rx),
            remote_addr: addr,
            profile: EndpointProfile::NATIVE,
            announced_compression: None,
            client_phase: WirePhase::Login,
            signal: Arc::new(WriterSignal::default()),
            report,
            reader_end: oneshot::channel().1,
            end: None,
            closes: false,
            inbound_switch: Some(mpsc::unbounded_channel().0),
            play_switch: None,
            queue: WriterQueue::default(),
            answer: watch::channel(None).1,
        };
        (
            raw,
            OutboundReceiver::new(outgoing_rx, report_sender),
            inbound_tx,
        )
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn with_profile(mut self, profile: &'static EndpointProfile) -> Self {
        self.profile = profile;
        self
    }
}

impl<T: FrameTransform> RawConnection<T> {
    pub fn send_written(&mut self) -> bool {
        self.queue.close();
        let handed = self.send_unsent();
        if handed.sent {
            self.signal.wake();
        }
        handed.room
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn send_written_deferred(&mut self, wakes: &mut WriterWakes) -> bool {
        self.queue.close();
        self.flush_unsent_deferred(wakes)
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn flush_unsent_deferred(&mut self, wakes: &mut WriterWakes) -> bool {
        let handed = self.send_unsent();
        if handed.sent {
            wakes.push(&self.signal);
        }
        handed.room
    }

    fn send_unsent(&mut self) -> HandOver {
        self.observe_writer();
        self.hand_over()
    }

    pub fn unsent_bytes(&self) -> usize {
        self.queue.closed_bytes()
    }

    #[must_use]
    pub fn round_trip(&self) -> Option<Duration> {
        self.answer.borrow().map(|answer| answer.round_trip)
    }

    pub fn announce_compression(&mut self, threshold: CompressionThreshold) {
        let Some(switches) = &self.inbound_switch else {
            warn!("compression announced after login_finished; ignored");
            return;
        };
        if self.profile.switch_mode() == SwitchMode::Immediate {
            let _ = switches.send(InboundSwitch::Now(threshold));
        }
        self.write_packet(&LoginCompression {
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

    fn send_inbound(&self, switch: InboundSwitch) {
        let Some(switches) = &self.inbound_switch else {
            warn!("inbound switch requested after login_finished; ignored");
            return;
        };
        let _ = switches.send(switch);
    }

    pub fn finish_login(&mut self, profile: GameProfile<'_>, session_id: Uuid) {
        let switches = self.inbound_switch.take();
        self.play_switch = switches.clone();
        match self.profile.switch_mode() {
            SwitchMode::Immediate => {
                self.write_packet(&login_26_3::ClientboundLoginFinished {
                    profile,
                    session_id,
                });
            }
            SwitchMode::Acknowledged => {
                self.write_packet(&ClientboundLoginFinished {
                    profile,
                    session_id,
                    options: OptionFlags::new()
                        .with_compression(self.announced_compression.is_some()),
                });
                if let Some(threshold) = self.announced_compression {
                    self.queue.switch_compression(threshold);
                    if let Some(switches) = switches {
                        let _ = switches.send(InboundSwitch::After {
                            packet_id: ServerboundLoginAcknowledged::ID,
                            threshold,
                        });
                    }
                }
            }
        }
    }

    pub fn check_play_moves(&mut self) {
        if let Some(switches) = &self.play_switch {
            let _ = switches.send(InboundSwitch::CheckPlay);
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

    pub fn end(&mut self) -> Option<EndReason> {
        self.observe_writer();
        self.end
    }

    #[must_use]
    pub fn report(&self) -> WriterReport {
        *self.report.borrow()
    }

    fn observe_writer(&mut self) {
        if self.end.is_some() {
            return;
        }
        let gone = self.report.has_changed().is_err();
        let ended = self.report.borrow().end;
        self.end = ended.or_else(|| gone.then_some(EndReason::Internal));
    }

    fn observe_reader(&mut self) {
        let Ok(reason) = self.reader_end.try_recv() else {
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
            self.queue.end(class);
            if self.hand_over().sent {
                self.signal.wake();
            }
        }
    }

    fn end_by_transform(
        &mut self,
        fault: mcrs_minecraft_protocol::frame::TransformFault,
    ) -> SendError {
        warn!("the queue ends the session: {fault}");
        let reason = *self.end.get_or_insert(EndReason::Transform(fault));
        self.queue.end(CloseClass::Internal);
        if self.hand_over().sent {
            self.signal.wake();
        }
        SendError::Ended(reason)
    }

    fn open(&mut self) -> Result<(), SendError> {
        self.observe_writer();
        self.end
            .map_or(Ok(()), |reason| Err(SendError::Ended(reason)))
    }

    fn forward_inbound_fact(&mut self) {
        let Some(fact) = self.queue.take_inbound_fact() else {
            return;
        };
        let switches = self.inbound_switch.as_ref().or(self.play_switch.as_ref());
        if let Some(switches) = switches {
            let _ = switches.send(InboundSwitch::Fact(fact));
        }
    }

    pub fn append<P: Encode + Packet>(&mut self, pkt: &P) -> Result<(), SendError> {
        self.open()?;
        let appended = self.queue.append(pkt);
        self.forward_inbound_fact();
        match appended {
            Ok(()) => {
                if P::SIDE == PacketSide::Clientbound {
                    let ids = PhaseIds::untranslated(self.profile);
                    self.client_phase = self.client_phase.after(P::ID, ids);
                }
                Ok(())
            }
            Err(AppendError::Encode(error)) => Err(error.into()),
            Err(AppendError::Transform(fault)) => Err(self.end_by_transform(fault)),
        }
    }

    pub fn append_records(&mut self, records: Bytes) -> Result<usize, SendError> {
        self.open()?;
        let appended = self.queue.append_records(records);
        self.forward_inbound_fact();
        appended.map_err(|fault| self.end_by_transform(fault))
    }

    pub fn append_deferred(&mut self, records: Bytes) -> Result<usize, SendError> {
        self.open()?;
        let appended = self.queue.append_deferred(records);
        self.forward_inbound_fact();
        appended.map_err(|fault| self.end_by_transform(fault))
    }

    pub fn fence(&mut self) {
        self.queue.fence();
    }

    pub fn append_shared(
        &mut self,
        packet: Bytes,
        frames: &mut SharedFrames,
    ) -> Result<SharedAppend, SendError> {
        self.open()?;
        let translated = self.queue.translate_shared(&packet);
        self.forward_inbound_fact();
        match translated {
            Ok(None) => {}
            Ok(Some(records)) => {
                self.queue.append_translated(records);
                return Ok(SharedAppend::Unframed);
            }
            Err(fault) => return Err(self.end_by_transform(fault)),
        }
        if !self.queue.frames_unchanged() {
            self.queue.append_shared(packet);
            return Ok(SharedAppend::Unframed);
        }
        let found = frames
            .frame(&packet, self.queue.compression())
            .map_err(|error| SendError::Encode(error.into()))?;
        let Some(found) = found else {
            self.queue.append_shared(packet);
            return Ok(SharedAppend::Unframed);
        };
        self.queue.append_framed(found.frame, packet);
        Ok(found.append)
    }

    pub fn append_unframed(&mut self, packet: Bytes) -> Result<(), SendError> {
        self.open()?;
        self.queue.append_shared(packet);
        Ok(())
    }

    pub fn reader_closed(&self) -> bool {
        self.recv.is_closed()
    }

    pub fn try_recv(&mut self) -> Result<Option<ReceivedPacket>, TryRecvError> {
        match self.recv.try_recv() {
            Ok(packet) => Ok(Some(packet)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => {
                self.observe_reader();
                Err(TryRecvError::Disconnected)
            }
        }
    }

    pub fn flush(&mut self) -> Result<(), SendError> {
        self.queue.close();
        let handed = self.send_unsent();
        let closed = (!handed.sent || !handed.room) && self.outgoing.is_closed();
        if handed.sent {
            self.signal.wake();
        }
        if closed {
            self.observe_writer();
            return Err(SendError::Ended(self.end.unwrap_or(EndReason::Internal)));
        }
        Ok(())
    }
}

impl<T: FrameTransform> WritePacket for RawConnection<T> {
    type Error = SendError;

    fn write_packet_fallible<P>(&mut self, packet: &P) -> Result<(), SendError>
    where
        P: Encode + Packet,
    {
        self.append(packet)
    }
}

#[cfg(test)]
#[cfg(not(target_family = "wasm"))]
mod tests {
    use super::*;
    use crate::DisconnectBodies;
    use mcrs_minecraft_protocol::configuration;
    use mcrs_minecraft_protocol::frame::{FrameError, MAX_FRAME_BODY, PacketFrame, TransformFault};
    use mcrs_minecraft_protocol::login::{ClientboundLoginDisconnect, LoginCompression};
    use mcrs_minecraft_protocol::status::PingRequest;
    use mcrs_minecraft_protocol::status::StatusResponse;
    use mcrs_minecraft_protocol::{Bounded, VarInt};
    use mcrs_minecraft_text::Text;
    use std::borrow::Cow;
    use std::future::Future;
    use std::task::Context;
    use std::task::Poll;
    use std::task::Waker;
    use std::time::Duration;

    #[derive(Clone, Default)]
    struct FrameStage;

    impl FrameTransform for FrameStage {
        fn inbound(
            &mut self,
            _frame: &PacketFrame,
            _out: &mut Vec<PacketFrame>,
        ) -> Result<Translated, TransformFault> {
            Ok(Translated::Unchanged)
        }

        fn outbound(
            &mut self,
            _packet: &[u8],
            _records: &mut BytesMut,
        ) -> Result<Translated, TransformFault> {
            Ok(Translated::Unchanged)
        }

        fn frame(
            &mut self,
            _packet: &[u8],
            _records: &mut BytesMut,
        ) -> Result<Translated, TransformFault> {
            Ok(Translated::Unchanged)
        }

        fn connection_packet<'a>(
            &'a mut self,
            _state: ConnectionState,
            native: &'a [u8],
        ) -> &'a [u8] {
            native
        }
    }

    fn shared_append<T: FrameTransform + Default>() -> SharedAppend {
        let (mut raw, _outbound, _inbound) = RawConnection::<T>::new_for_test_full(8);
        let packet = Bytes::from_static(&[0x05, 1, 2, 3]);
        let mut frames = SharedFrames::default();
        frames.add_recipient(&packet);
        frames.add_recipient(&packet);
        raw.append_shared(packet, &mut frames).unwrap()
    }

    #[test]
    fn a_shared_packet_reaches_the_frame_stage_of_a_transform_that_has_one() {
        assert_eq!(shared_append::<Identity>(), SharedAppend::FrameMade);
        assert_eq!(shared_append::<FrameStage>(), SharedAppend::Unframed);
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
        let decoder = PacketDecoder::new();
        let (_switch, switches) = mpsc::unbounded_channel();
        let inbound = Inbound::FromClient;
        let (sender, mut receiver) = inbound::channel(inbound.capacity(), inbound.payload_budget());
        let mut reading = Box::pin(reader_loop(
            &wire[..],
            FrameReader {
                dec: decoder,
                compression: threshold,
                switches,
                transform: Identity,
                state: None,
                answers: None,
            },
            sender,
            oneshot::channel().0,
        ));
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
        let (switch, switches) = mpsc::unbounded_channel();
        switch
            .send(InboundSwitch::CipherAfter { packet_id: 1, key })
            .unwrap();
        let inbound = Inbound::FromClient;
        let (sender, mut receiver) = inbound::channel(inbound.capacity(), inbound.payload_budget());
        let mut reading = Box::pin(reader_loop(
            &wire[..],
            FrameReader {
                dec: PacketDecoder::new(),
                compression: CompressionThreshold(-1),
                switches,
                transform: Identity,
                state: None,
                answers: None,
            },
            sender,
            oneshot::channel().0,
        ));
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
        let (switch, switches) = mpsc::unbounded_channel();
        switch
            .send(InboundSwitch::HoldAfter { packet_id: 1 })
            .unwrap();
        let inbound = Inbound::FromClient;
        let (sender, mut receiver) = inbound::channel(inbound.capacity(), inbound.payload_budget());
        let mut reading = Box::pin(reader_loop(
            &wire[..],
            FrameReader {
                dec: PacketDecoder::new(),
                compression: CompressionThreshold(-1),
                switches,
                transform: Identity,
                state: None,
                answers: None,
            },
            sender,
            oneshot::channel().0,
        ));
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

    #[test]
    fn packets_cross_a_duplex_stream_with_the_threshold_set_between_two() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let (near, far) = tokio::io::duplex(64 * 1024);
            let mut writer = PacketIo::new(near);
            let mut reader = PacketIo::new(far);
            let json = "a".repeat(1000);
            let ping = PingRequest { payload: 7 };
            let status = StatusResponse { json: &json };

            tokio::time::timeout(Duration::from_secs(10), async {
                writer
                    .send_packet(&LoginCompression {
                        threshold: VarInt(256),
                    })
                    .await
                    .unwrap();
                writer.compression_announced(CompressionThreshold(256), SwitchMode::Immediate);
                writer.send_packet(&ping).await.unwrap();
                writer.send_packet(&status).await.unwrap();

                let (id, frame) = reader.recv_frame().await.unwrap();
                assert_eq!(id, LoginCompression::ID);
                let compression = LoginCompression::decode(&mut &frame[..]).unwrap();
                reader.compression_announced(
                    CompressionThreshold(compression.threshold.0),
                    SwitchMode::Immediate,
                );

                let (id, frame) = reader.recv_frame().await.unwrap();
                assert_eq!(id, PingRequest::ID);
                assert_eq!(&frame[..], &body_of(&ping)[..]);

                let (id, frame) = reader.recv_frame().await.unwrap();
                assert_eq!(id, StatusResponse::ID);
                assert_eq!(&frame[..], &body_of(&status)[..]);
            })
            .await
            .unwrap();
        });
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
                remote,
                profile,
                Inbound::FromClient,
                Identity,
                own,
            ),
            peer,
        )
    }

    fn login_disconnect() -> ConnectionPackets {
        ConnectionPackets {
            disconnect: DisconnectBodies::default()
                .with(
                    CloseClass::Protocol,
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

    async fn frames_until_eof(peer: &mut tokio::net::TcpStream) -> Vec<Bytes> {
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
        record.extend_from_slice(&u32::try_from(body.len()).unwrap().to_be_bytes());
        record.extend_from_slice(&body);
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
                    loopback_with(profile, Some(login_disconnect())).await;
                if awaits_acknowledgement {
                    connection.finish_login(steve(), Uuid::nil());
                }
                connection
                    .append_records(record_of(MAX_FRAME_BODY + 1))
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
        raw.append(&PingRequest { payload: 1 }).unwrap();
        drop(outbound);
        assert!(raw.flush().is_err());
    }

    #[test]
    fn a_dead_socket_ends_the_session_by_io_and_not_by_budget() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let (mut connection, peer) = loopback_with(v26_3(), Some(login_disconnect())).await;
            drop(peer);
            let reason = tokio::time::timeout(Duration::from_secs(10), async {
                loop {
                    if connection.append(&PingRequest { payload: 7 }).is_ok() {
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
            let (mut connection, mut peer) = loopback_with(v26_3(), Some(login_disconnect())).await;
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

    fn timed_out() -> configuration::ClientboundDisconnect {
        configuration::ClientboundDisconnect {
            reason: Text::translate("disconnect.timeout", []),
        }
    }

    fn beating(capacity: usize) -> (RawConnection, tokio::io::DuplexStream) {
        let (stream, peer) = tokio::io::duplex(capacity);
        let own = ConnectionPackets {
            disconnect: DisconnectBodies::default()
                .with(CloseClass::Timeout, &timed_out())
                .unwrap(),
            keep_alive: KeepAliveSource::Connection,
        };
        let connection = PacketIo::new(stream).into_raw_connection(
            SocketAddr::from(([127, 0, 0, 1], 0)),
            EndpointProfile::NATIVE,
            Inbound::FromClient,
            Identity,
            Some(own),
        );
        (connection, peer)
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
            assert_eq!(connection.round_trip(), None);
            encoder
                .append_packet(&configuration::ServerboundKeepAlive(keep_alive), plain)
                .unwrap();
            peer.write_all(&encoder.take()).await.unwrap();
            next_received(&mut connection).await;
            assert!(connection.round_trip().is_some());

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
                    connection.append_records(record_of(BATCH)).unwrap();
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
            connection.append_records(record_of(256 * 1024)).unwrap();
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
                connection.append_records(record_of(1024)).unwrap();
                connection.flush().unwrap();
            }
            assert!(connection.unsent_bytes() > 0, "the writer has no room");
            connection.append(&PingRequest { payload: 7 }).unwrap();
            drop(connection);

            let mut rest = Vec::new();
            peer.read_to_end(&mut rest).await.unwrap();
            let mut wire = BytesMut::from(&rest[..]);
            let mut last = None;
            let mut count = 0;
            while !wire.is_empty() {
                last = Some(mcrs_minecraft_protocol::frame::split_frame(&mut wire).unwrap());
                count += 1;
            }
            assert_eq!(count, 3 * OUTBOUND_CHANNEL_CAPACITY + 1);
            assert_eq!(last.as_ref().map(packet_id_of), Some(PingRequest::ID));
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
            connection.append(&PingRequest { payload: 7 }).unwrap();
            connection.append(&status).unwrap();
            connection.flush().unwrap();

            let mut wire = BytesMut::new();
            let mut frames = Vec::new();
            tokio::time::timeout(Duration::from_secs(10), async {
                while frames.len() < 3 {
                    match mcrs_minecraft_protocol::frame::split_frame(&mut wire) {
                        Ok(frame) => frames.push(frame),
                        Err(error) if error.is_incomplete() => {
                            peer.read_buf(&mut wire).await.unwrap();
                        }
                        Err(error) => panic!("{error}"),
                    }
                }
            })
            .await
            .unwrap();
            let leading_var_int = |frame: &Bytes| VarInt::decode(&mut &frame[..]).unwrap().0;
            assert_eq!(leading_var_int(&frames[0]), LoginCompression::ID);
            assert_eq!(leading_var_int(&frames[1]), 0);
            let status_length = 1 + body_of(&status).len();
            assert_eq!(leading_var_int(&frames[2]) as usize, status_length);
            assert!(frames[2].len() < status_length);
        });
    }

    #[test]
    fn deferred_wake_delivers_batch_and_dropped_connection_closes_socket() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let mut wakes = WriterWakes::on_runtime(runtime.handle().clone());
        let (mut connection, mut peer) = runtime.block_on(loopback(v26_3()));
        let ping = PingRequest { payload: 7 };
        connection.append(&ping).unwrap();
        assert!(connection.send_written_deferred(&mut wakes));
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
            connection.append(&PingRequest { payload: 7 }).unwrap();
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
            connection.finish_login(
                GameProfile {
                    id: Uuid::nil(),
                    username: mcrs_minecraft_protocol::Bounded("Steve"),
                    properties: Cow::default(),
                },
                Uuid::nil(),
            );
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
            connection.finish_login(
                GameProfile {
                    id: Uuid::nil(),
                    username: mcrs_minecraft_protocol::Bounded("Steve"),
                    properties: Cow::default(),
                },
                Uuid::nil(),
            );
            connection.append(&PingRequest { payload: 7 }).unwrap();
            connection.flush().unwrap();

            let mut wire = BytesMut::new();
            let mut frames = Vec::new();
            tokio::time::timeout(Duration::from_secs(10), async {
                while frames.len() < 3 {
                    match mcrs_minecraft_protocol::frame::split_frame(&mut wire) {
                        Ok(frame) => frames.push(frame),
                        Err(error) if error.is_incomplete() => {
                            peer.read_buf(&mut wire).await.unwrap();
                        }
                        Err(error) => panic!("{error}"),
                    }
                }
            })
            .await
            .unwrap();
            let leading_var_int = |frame: &Bytes| VarInt::decode(&mut &frame[..]).unwrap().0;
            assert_eq!(
                leading_var_int(&frames[2]),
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
            connection.finish_login(
                GameProfile {
                    id: Uuid::nil(),
                    username: mcrs_minecraft_protocol::Bounded("Steve"),
                    properties: Cow::default(),
                },
                Uuid::nil(),
            );
            connection.check_play_moves();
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
            assert!(matches!(verdicts[4], Some(Verdict::Pass(_))));
            assert_eq!(verdicts[5], None);
        });
    }
}
