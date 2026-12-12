use crate::inbound;
use crate::inbound::InboundReceiver;
use crate::inbound::InboundSender;
#[cfg(not(target_family = "wasm"))]
use crate::outbound::OutboundReceiver;
use crate::outbound::{FrameWriter, OutboundBatch, WriterQueue};
use crate::shared_frames::{SharedAppend, SharedFrames};
use crate::writer_signal::WriterSignal;
#[cfg(not(target_family = "wasm"))]
use crate::writer_wakes::WriterWakes;
use crate::{Instant, ReceivedPacket};
use bytes::{Bytes, BytesMut};
use mcrs_minecraft_cipher::{StreamDecryptor, StreamEncryptor, StreamKey};
use mcrs_minecraft_key_exchange::StreamKeyPair;
use mcrs_minecraft_move_validate::{Verdict, check_serverbound};
use mcrs_minecraft_protocol::packets::configuration::serverbound::ServerboundFinishConfiguration;
use mcrs_minecraft_protocol::packets::game::serverbound::ServerboundConfigurationAcknowledged;
use mcrs_minecraft_protocol::packets::login::clientbound::{
    ClientboundLoginFinished, LoginCompression, OptionFlags,
};
use mcrs_minecraft_protocol::packets::login::serverbound::ServerboundLoginAcknowledged;
use mcrs_minecraft_protocol::packets::login_26_3;
use mcrs_minecraft_protocol::profile::GameProfile;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{
    CompressionThreshold, Decode, Encode, Packet, PacketDecoder, PacketEncoder, VarInt, WritePacket,
};
use mcrs_minecraft_protocol::{LoginVersion, SwitchMode};
use std::io;
use std::io::ErrorKind;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufWriter};
use tokio::sync::mpsc;
use tokio::sync::mpsc::error::{TryRecvError, TrySendError};
use tracing::{error, warn};

#[cfg(not(target_family = "wasm"))]
pub trait MaybeSend: Send {}
#[cfg(not(target_family = "wasm"))]
impl<T: Send> MaybeSend for T {}
#[cfg(target_family = "wasm")]
pub trait MaybeSend {}
#[cfg(target_family = "wasm")]
impl<T> MaybeSend for T {}

#[cfg(not(target_family = "wasm"))]
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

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

    pub async fn acknowledge_login(&mut self, options: OptionFlags) -> anyhow::Result<()> {
        self.apply_options(options, &ServerboundLoginAcknowledged, None)
            .await
    }

    pub async fn apply_options<P>(
        &mut self,
        options: OptionFlags,
        acknowledgement: &P,
        keys: Option<&StreamKeyPair>,
    ) -> anyhow::Result<()>
    where
        P: Packet + Encode,
    {
        let cipher = if options.cipher() {
            anyhow::ensure!(
                !self.cipher_inbound_is_on(),
                "the server asked for encryption that is already on"
            );
            let keys = keys.ok_or_else(|| {
                anyhow::anyhow!("the server asked for encryption before a key exchange")
            })?;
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

    pub async fn recv_frame(&mut self) -> anyhow::Result<(i32, Bytes)> {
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

    pub async fn send_packet<P>(&mut self, pkt: &P) -> anyhow::Result<()>
    where
        P: Packet + Encode,
    {
        self.enc.append_packet(pkt, self.outbound)?;
        self.flush().await
    }

    pub(crate) async fn send_encoded(&mut self, frame: &[u8]) -> anyhow::Result<()> {
        self.stream.write_all(frame).await?;
        Ok(())
    }

    pub async fn flush(&mut self) -> anyhow::Result<()> {
        let mut bytes = self.enc.take();
        if let Some(cipher) = &mut self.outbound_cipher {
            cipher.encrypt(&mut bytes);
        }
        self.stream.write_all(&bytes).await?;
        Ok(())
    }

    pub async fn recv_packet<'a, P>(&'a mut self) -> anyhow::Result<P>
    where
        P: Packet + Decode<'a>,
    {
        let (id, body) = self.recv_frame().await?;
        anyhow::ensure!(
            id == P::ID,
            "expected {} (id {}), received id {id}",
            P::NAME,
            P::ID
        );
        self.buf = body;
        decode_body(&self.buf)
    }

    pub fn into_raw_connection(
        self,
        remote_addr: SocketAddr,
        login_version: LoginVersion,
        inbound: Inbound,
    ) -> RawConnection
    where
        S: ByteStream,
    {
        let (incoming_sender, incoming_receiver) =
            inbound::channel(inbound.capacity(), inbound.payload_budget());
        let (outgoing_sender, outgoing_receiver) =
            mpsc::channel::<OutboundBatch>(OUTBOUND_CHANNEL_CAPACITY);
        let signal = Arc::new(WriterSignal::default());

        let queue = WriterQueue::new(self.outbound);
        let (reader, writer) = self.stream.split_stream();
        let (inbound_switch, switches) = mpsc::unbounded_channel();
        if let Some(cipher) = self.inbound_cipher {
            let _ = inbound_switch.send(InboundSwitch::Resume(Box::new(cipher)));
        }
        let writer = writer_loop(
            outgoing_receiver,
            writer,
            FrameWriter::new(self.enc, self.outbound).with_cipher(self.outbound_cipher),
            Arc::clone(&signal),
        );

        #[cfg(not(target_family = "wasm"))]
        {
            tokio::spawn(read_until_closed(
                reader,
                self.dec,
                self.inbound,
                switches,
                incoming_sender,
            ));
            tokio::spawn(writer);
        }
        #[cfg(target_family = "wasm")]
        {
            wasm_bindgen_futures::spawn_local(reader_loop(
                reader,
                self.dec,
                self.inbound,
                switches,
                incoming_sender,
            ));
            wasm_bindgen_futures::spawn_local(writer);
        }

        RawConnection {
            outgoing: outgoing_sender,
            recv: incoming_receiver,
            remote_addr,
            login_version,
            announced_compression: None,
            awaits_login_acknowledgement: false,
            signal,
            handed_at: Instant::now(),
            inbound_switch: Some(inbound_switch),
            play_switch: None,
            queue,
        }
    }
}

impl<S> WritePacket for PacketIo<S> {
    fn write_packet_fallible<P>(&mut self, packet: &P) -> anyhow::Result<()>
    where
        P: Encode + Packet,
    {
        self.enc.append_packet(packet, self.outbound)
    }
}

pub(crate) fn decode_body<'a, P: Decode<'a> + Packet>(body: &'a [u8]) -> anyhow::Result<P> {
    let mut r = body;
    let packet =
        anyhow::Context::with_context(P::decode(&mut r), || format!("reading {}", P::NAME))?;
    anyhow::ensure!(r.is_empty(), "{} bytes left over in {}", r.len(), P::NAME);
    Ok(packet)
}

#[cfg(not(target_family = "wasm"))]
async fn read_until_closed<R: AsyncRead + Unpin>(
    mut reader: R,
    dec: PacketDecoder,
    threshold: CompressionThreshold,
    switches: mpsc::UnboundedReceiver<InboundSwitch>,
    incoming_sender: InboundSender,
) {
    let connection = incoming_sender.packets.clone();
    tokio::select! {
        () = reader_loop(&mut reader, dec, threshold, switches, incoming_sender) => {}
        () = connection.closed() => {}
    }
    drop(connection);
    let drain = async {
        let mut scratch = [0; READ_BUF_SIZE];
        while matches!(reader.read(&mut scratch).await, Ok(n) if n != 0) {}
    };
    let _ = tokio::time::timeout(CLOSE_TIMEOUT, drain).await;
}

async fn reader_loop<R: AsyncRead + Unpin>(
    mut reader: R,
    mut dec: PacketDecoder,
    compression: CompressionThreshold,
    switches: mpsc::UnboundedReceiver<InboundSwitch>,
    mut incoming_sender: InboundSender,
) {
    let mut switches = Some(switches);
    let mut raw = BytesMut::new();
    let mut state = InboundState::new(compression);
    let mut last: Option<Instant> = None;
    loop {
        if !state.sync(&mut switches, &mut raw).await {
            break;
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
                    Ok(0) => {
                        warn!("Connection closed!");
                        break;
                    }
                    Ok(_) => state.decrypt_from(&mut raw, start),
                    Err(e) => {
                        error!("error reading data from stream: {e}");
                        break;
                    }
                }
                continue;
            }
            Err(e) => {
                warn!("error decoding packet: {e}");
                break;
            }
        };

        state.frame_done(frame.id, &mut raw);

        let now = Instant::now();
        let timestamp = last
            .and_then(|last| last.checked_add(Duration::from_nanos(1)))
            .map_or(now, |next| next.max(now));
        last = Some(timestamp);
        let verdict = state.judge(frame.id, &frame.body);
        let packet = ReceivedPacket {
            timestamp,
            id: frame.id,
            payload: frame.body,
            verdict,
        };

        if incoming_sender.send(packet).await.is_err() {
            warn!("error sending incoming packet: receiver dropped");
            break;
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
    play: PlayChecks,
    cipher: Option<StreamDecryptor>,
    cipher_after: Option<(i32, StreamKey)>,
    hold_after: Option<i32>,
    held: bool,
}

impl InboundState {
    fn new(compression: CompressionThreshold) -> Self {
        Self {
            compression,
            compression_after: None,
            play: PlayChecks::Off,
            cipher: None,
            cipher_after: None,
            hold_after: None,
            held: false,
        }
    }

    async fn sync(
        &mut self,
        switches: &mut Option<mpsc::UnboundedReceiver<InboundSwitch>>,
        raw: &mut BytesMut,
    ) -> bool {
        loop {
            let Some(receiver) = switches else {
                return !self.held;
            };
            let message = if self.held {
                receiver.recv().await
            } else {
                match receiver.try_recv() {
                    Ok(message) => Some(message),
                    Err(mpsc::error::TryRecvError::Empty) => return true,
                    Err(mpsc::error::TryRecvError::Disconnected) => {
                        *switches = None;
                        continue;
                    }
                }
            };
            let Some(message) = message else {
                return false;
            };
            self.apply(message, raw);
        }
    }

    fn apply(&mut self, switch: InboundSwitch, raw: &mut BytesMut) {
        match switch {
            InboundSwitch::Now(threshold) => self.compression = threshold,
            InboundSwitch::After {
                packet_id,
                threshold,
            } => self.compression_after = Some((packet_id, threshold)),
            InboundSwitch::CheckPlay => self.play = PlayChecks::AfterConfiguration,
            InboundSwitch::Cipher(key) => self.start_cipher(&key, raw),
            InboundSwitch::Resume(cipher) => self.cipher = Some(*cipher),
            InboundSwitch::CipherAfter { packet_id, key } => {
                self.cipher_after = Some((packet_id, key));
            }
            InboundSwitch::HoldAfter { packet_id } => self.hold_after = Some(packet_id),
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
        let verdict = self.play.check(frame_id, body);
        self.play = self.play.after(frame_id);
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

async fn writer_loop<W: AsyncWrite + Unpin>(
    mut rx: mpsc::Receiver<OutboundBatch>,
    sink: W,
    mut frames: FrameWriter,
    signal: Arc<WriterSignal>,
) {
    let mut writer = BufWriter::with_capacity(64 * 1024, sink);
    let mut chunks = Vec::new();
    loop {
        let closed = signal.is_closed();
        match rx.try_recv() {
            Ok(batch) => {
                frames.frame_into(batch, &mut chunks);
                for chunk in chunks.drain(..) {
                    if writer.write_all(&chunk).await.is_err() {
                        signal.mark_disconnected();
                        return;
                    }
                }
            }
            Err(TryRecvError::Empty) => {
                if writer.flush().await.is_err() {
                    signal.mark_disconnected();
                    return;
                }
                if closed {
                    return;
                }
                signal.woken().await;
            }
            Err(TryRecvError::Disconnected) => break,
        }
    }
    let _ = writer.flush().await;
}

pub struct RawConnection {
    outgoing: mpsc::Sender<OutboundBatch>,
    recv: InboundReceiver,
    pub remote_addr: SocketAddr,
    login_version: LoginVersion,
    announced_compression: Option<CompressionThreshold>,
    awaits_login_acknowledgement: bool,
    queue: WriterQueue,
    handed_at: Instant,
    signal: Arc<WriterSignal>,
    inbound_switch: Option<mpsc::UnboundedSender<InboundSwitch>>,
    play_switch: Option<mpsc::UnboundedSender<InboundSwitch>>,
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
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PlayChecks {
    Off,
    AfterConfiguration,
    On,
}

impl PlayChecks {
    fn check(self, frame_id: i32, body: &[u8]) -> Option<Verdict> {
        (self == Self::On).then(|| check_serverbound(frame_id, body))
    }

    fn after(self, frame_id: i32) -> Self {
        match self {
            Self::AfterConfiguration if frame_id == ServerboundFinishConfiguration::ID => Self::On,
            Self::On if frame_id == ServerboundConfigurationAcknowledged::ID => Self::Off,
            other => other,
        }
    }
}

impl Drop for RawConnection {
    fn drop(&mut self) {
        self.signal.close();
    }
}

impl RawConnection {
    #[cfg(not(target_family = "wasm"))]
    pub fn new_for_test_full(
        outgoing_capacity: usize,
    ) -> (Self, OutboundReceiver, mpsc::Sender<ReceivedPacket>) {
        let (outgoing_tx, outgoing_rx) = mpsc::channel::<OutboundBatch>(outgoing_capacity);
        let (inbound_tx, inbound_rx) = mpsc::channel::<ReceivedPacket>(128);
        let addr = SocketAddr::from(([127, 0, 0, 1], 0));
        let raw = RawConnection {
            outgoing: outgoing_tx,
            recv: InboundReceiver::from_packets(inbound_rx),
            remote_addr: addr,
            login_version: LoginVersion::OWN,
            announced_compression: None,
            awaits_login_acknowledgement: false,
            signal: Arc::new(WriterSignal::default()),
            handed_at: Instant::now(),
            inbound_switch: Some(mpsc::unbounded_channel().0),
            play_switch: None,
            queue: WriterQueue::default(),
        };
        (raw, OutboundReceiver::new(outgoing_rx), inbound_tx)
    }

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
        let mut sent = false;
        while let Some(batch) = self.queue.pop() {
            match self.outgoing.try_send(batch) {
                Ok(()) => {
                    sent = true;
                    self.handed_at = Instant::now();
                }
                Err(TrySendError::Full(batch)) => {
                    self.queue.push_front(batch);
                    return HandOver { sent, room: false };
                }
                Err(TrySendError::Closed(_)) => return HandOver { sent, room: false },
            }
        }
        HandOver { sent, room: true }
    }

    pub fn unsent_bytes(&self) -> usize {
        self.queue.closed_bytes()
    }

    pub fn since_handover(&self) -> std::time::Duration {
        self.handed_at.elapsed()
    }

    pub fn announce_compression(&mut self, threshold: CompressionThreshold) {
        let Some(switches) = &self.inbound_switch else {
            warn!("compression announced after login_finished; ignored");
            return;
        };
        if self.login_version.switch_mode() == SwitchMode::Immediate {
            let _ = switches.send(InboundSwitch::Now(threshold));
        }
        self.write_packet(&LoginCompression {
            threshold: VarInt(threshold.0),
        });
        self.announced_compression = Some(threshold);
        if self.login_version.switch_mode() == SwitchMode::Immediate {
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
        match self.login_version.switch_mode() {
            SwitchMode::Immediate => {
                self.write_packet(&login_26_3::clientbound::ClientboundLoginFinished {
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
                self.awaits_login_acknowledgement = true;
            }
        }
    }

    pub fn check_play_moves(&mut self) {
        if let Some(switches) = &self.play_switch {
            let _ = switches.send(InboundSwitch::CheckPlay);
        }
    }

    pub fn login_acknowledged(&mut self) {
        self.awaits_login_acknowledgement = false;
    }

    pub fn awaits_login_acknowledgement(&self) -> bool {
        self.awaits_login_acknowledgement
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn with_login_version(mut self, login_version: LoginVersion) -> Self {
        self.login_version = login_version;
        self
    }

    #[must_use]
    pub fn login_version(&self) -> LoginVersion {
        self.login_version
    }

    pub fn disconnected(&self) -> bool {
        self.signal.disconnected()
    }

    pub fn append<P: Encode + Packet>(&mut self, pkt: &P) -> anyhow::Result<()> {
        self.queue.append(pkt)
    }

    pub fn append_records(&mut self, records: Bytes) -> usize {
        self.queue.append_records(records)
    }

    pub fn append_deferred(&mut self, records: Bytes) -> usize {
        self.queue.append_deferred(records)
    }

    pub fn fence(&mut self) {
        self.queue.fence();
    }

    pub fn append_shared(
        &mut self,
        packet: Bytes,
        frames: &mut SharedFrames,
    ) -> anyhow::Result<SharedAppend> {
        let Some(found) = frames.frame(&packet, self.queue.compression())? else {
            self.queue.append_shared(packet);
            return Ok(SharedAppend::Unframed);
        };
        self.queue.append_framed(found.frame);
        Ok(found.append)
    }

    pub fn reader_closed(&self) -> bool {
        self.recv.is_closed()
    }

    pub fn try_recv(&mut self) -> Result<Option<ReceivedPacket>, TryRecvError> {
        match self.recv.try_recv() {
            Ok(packet) => Ok(Some(packet)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(TryRecvError::Disconnected),
        }
    }

    pub fn flush(&mut self) -> anyhow::Result<()> {
        self.send_written();
        anyhow::ensure!(!self.outgoing.is_closed(), "connection closed");
        Ok(())
    }
}

impl WritePacket for RawConnection {
    fn write_packet_fallible<P>(&mut self, packet: &P) -> anyhow::Result<()>
    where
        P: Encode + Packet,
    {
        self.queue.append(packet)
    }
}

#[cfg(test)]
#[cfg(not(target_family = "wasm"))]
mod tests {
    use super::*;
    use mcrs_minecraft_protocol::VarInt;
    use mcrs_minecraft_protocol::packets::login::clientbound::LoginCompression;
    use mcrs_minecraft_protocol::packets::ping::serverbound::PingRequest;
    use mcrs_minecraft_protocol::packets::status::clientbound::StatusResponse;
    use std::borrow::Cow;
    use std::future::Future;
    use std::task::Context;
    use std::task::Poll;
    use std::task::Waker;
    use std::time::Duration;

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
        let mut reading = Box::pin(reader_loop(&wire[..], decoder, threshold, switches, sender));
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
            PacketDecoder::new(),
            CompressionThreshold(-1),
            switches,
            sender,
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
            PacketDecoder::new(),
            CompressionThreshold(-1),
            switches,
            sender,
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

    async fn loopback(login_version: LoginVersion) -> (RawConnection, tokio::net::TcpStream) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let peer = tokio::net::TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (stream, remote) = listener.accept().await.unwrap();
        (
            PacketIo::new(stream).into_raw_connection(remote, login_version, Inbound::FromClient),
            peer,
        )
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
            let (mut connection, mut peer) = loopback(LoginVersion::V26_3).await;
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
        let (mut connection, mut peer) = runtime.block_on(loopback(LoginVersion::V26_3));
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
            let (mut connection, mut peer) = loopback(LoginVersion::V26_3).await;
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
            let (mut connection, mut peer) = loopback(LoginVersion::OWN).await;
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
            let (mut connection, mut peer) = loopback(LoginVersion::OWN).await;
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
        let move_player_pos = mcrs_minecraft_protocol::packets::table::row_of(
            mcrs_minecraft_protocol::packets::table::game_serverbound::NAMES,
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
            let (mut connection, mut peer) = loopback(LoginVersion::V26_3).await;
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
                frame(move_player_pos, &not_finite),
                frame(ServerboundFinishConfiguration::ID, &[]),
                frame(move_player_pos, &not_finite),
                frame(ServerboundConfigurationAcknowledged::ID, &[]),
                frame(move_player_pos, &not_finite),
            ]
            .concat();
            peer.write_all(&wire).await.unwrap();

            let mut verdicts = Vec::new();
            for _ in 0..5 {
                verdicts.push(next_received(&mut connection).await.verdict);
            }
            let refused = Some(Verdict::Disconnect(
                mcrs_minecraft_move_validate::Disconnect::InvalidPlayerMovement,
            ));
            assert_eq!(verdicts[..3], [None, None, refused]);
            assert!(matches!(verdicts[3], Some(Verdict::Pass(_))));
            assert_eq!(verdicts[4], None);
        });
    }
}
