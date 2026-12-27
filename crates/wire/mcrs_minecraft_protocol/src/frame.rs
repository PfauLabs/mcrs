use bytes::{Buf, Bytes, BytesMut};
use derive_more::{From, Into};
use flate2::{Compress, Compression, Decompress, FlushCompress, FlushDecompress, Status};
use thiserror::Error;

use crate::{ConnectionState, Decode, EndpointProfile, PacketEncoder, VarInt};

pub const MAX_FRAME_BODY: usize = 2_097_151;

pub const MAX_UNCOMPRESSED_PACKET: usize = 8_388_608;

const MAX_LENGTH_BYTES: usize = 3;

const MAX_DATA_LENGTH_BYTES: usize = 4;

const MIN_INFLATE_STEP: usize = 4096;

const MIN_DEFLATE_STEP: usize = 4096;

const COMPRESSION_LEVEL: u32 = 5;

const STORED_BLOCK_HEADER_BYTES: usize = 5;

const ADLER_BYTES: usize = 4;

const ZLIB_HEADER_BYTES: usize = 2;

const HEADED_OVERHEAD_BYTES: usize = MAX_DATA_LENGTH_BYTES
    + ZLIB_HEADER_BYTES
    + STORED_BLOCK_HEADER_BYTES
    + PacketHead::MAX_BYTES
    + ADLER_BYTES;

const ADLER_MODULUS: u64 = 65_521;

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, From, Into)]
pub struct CompressionThreshold(pub i32);

impl CompressionThreshold {
    #[must_use]
    pub fn is_on(self) -> bool {
        self.0 >= 0
    }

    #[must_use]
    pub fn compresses(self, packet_len: usize) -> bool {
        usize::try_from(self.0).is_ok_and(|threshold| packet_len >= threshold)
    }
}

impl Default for CompressionThreshold {
    fn default() -> Self {
        Self(-1)
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Error)]
pub enum FrameError {
    #[error("incomplete frame length")]
    IncompleteLength,
    #[error("frame length is wider than three bytes")]
    MalformedLength,
    #[error("frame length is zero")]
    ZeroLength,
    #[error("frame body is {missing} bytes short")]
    ShortBody { missing: usize },
    #[error("malformed data length")]
    MalformedDataLength,
    #[error("compressed packet of {declared} bytes is below the threshold of {threshold}")]
    BelowThreshold { declared: usize, threshold: usize },
    #[error("compressed packet of {declared} bytes is above the maximum")]
    AboveMaximum { declared: usize },
    #[error("compressed packet declared {declared} bytes but holds {inflated}")]
    ShortStream { declared: usize, inflated: usize },
    #[error("compressed packet holds more than it declared")]
    TrailingData,
    #[error("corrupt compressed stream")]
    CorruptStream,
    #[error("a packet must hold at least its id")]
    EmptyPacket,
    #[error("packet of {len} bytes is above the maximum")]
    PacketTooLarge { len: usize },
    #[error("frame of {len} bytes is wider than its length can state")]
    FrameTooLarge { len: usize },
    #[error("the compressor refused the packet")]
    CompressionFailed,
    #[error("malformed packet id")]
    MalformedId,
}

impl FrameError {
    pub fn is_incomplete(&self) -> bool {
        matches!(self, Self::IncompleteLength | Self::ShortBody { .. })
    }
}

fn deflate(
    compress: &mut Option<Compress>,
    packet: &[u8],
    out: &mut Vec<u8>,
) -> Result<(), FrameError> {
    let compress =
        compress.get_or_insert_with(|| Compress::new(Compression::new(COMPRESSION_LEVEL), true));
    if compress.total_in() > 0 {
        compress.reset();
    }
    loop {
        out.reserve(MIN_DEFLATE_STEP);
        let read = compress.total_in() as usize;
        let out_before = compress.total_out();
        let status = compress
            .compress_vec(
                packet.get(read..).unwrap_or_default(),
                out,
                FlushCompress::Finish,
            )
            .map_err(|_| FrameError::CompressionFailed)?;
        if status == Status::StreamEnd {
            return Ok(());
        }
        let progressed = compress.total_out() != out_before || compress.total_in() as usize != read;
        if !progressed {
            return Err(FrameError::CompressionFailed);
        }
    }
}

pub(crate) fn append_frame(
    out: &mut Vec<u8>,
    packet: &[u8],
    threshold: CompressionThreshold,
    compress: &mut Option<Compress>,
) -> Result<(), FrameError> {
    let start = out.len();
    let result = append_frame_at(out, start, packet, threshold, compress);
    if result.is_err() {
        out.truncate(start);
    }
    result
}

fn append_frame_at(
    out: &mut Vec<u8>,
    start: usize,
    packet: &[u8],
    threshold: CompressionThreshold,
    compress: &mut Option<Compress>,
) -> Result<(), FrameError> {
    let len = packet.len();
    if len == 0 {
        return Err(FrameError::EmptyPacket);
    }

    if !threshold.compresses(len) {
        let data_length = threshold.is_on().then_some(0);
        let body = len + data_length.map_or(0, |_| 1);
        check_body(body)?;
        let (prefix, width) = body_prefix(body, data_length);
        out.reserve(width + len);
        out.extend_from_slice(prefix.get(..width).unwrap_or_default());
        out.extend_from_slice(packet);
        return Ok(());
    }

    if len > MAX_UNCOMPRESSED_PACKET {
        return Err(FrameError::PacketTooLarge { len });
    }
    deflate(compress, packet, out)?;
    let body = VarInt(len as i32).written_size() + out.len() - start;
    check_body(body)?;
    insert_before_packet(out, start, body_prefix(body, Some(len)));
    Ok(())
}

#[derive(Copy, Clone, Debug)]
pub struct PacketHead {
    id: i32,
    bytes: [u8; Self::MAX_BYTES],
    width: u8,
}

impl PacketHead {
    pub const MAX_BYTES: usize = 2 * VarInt::MAX_SIZE;

    #[must_use]
    pub fn new(id: i32, field: VarInt) -> Self {
        let mut bytes = [0; Self::MAX_BYTES];
        let width = put_var_int(&mut bytes, 0, id as u32 as usize);
        let width = put_var_int(&mut bytes, width, field.0 as u32 as usize);
        Self {
            id,
            bytes,
            width: width as u8,
        }
    }

    #[must_use]
    pub fn id(&self) -> i32 {
        self.id
    }

    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        self.bytes
            .get(..usize::from(self.width))
            .unwrap_or_default()
    }
}

#[derive(Clone, Debug)]
pub struct DeflatedBody {
    zlib_header: [u8; ZLIB_HEADER_BYTES],
    blocks: Bytes,
    adler: u32,
    len: usize,
}

impl DeflatedBody {
    pub(crate) fn deflate(
        body: &[u8],
        scratch: &mut Vec<u8>,
        compress: &mut Option<Compress>,
    ) -> Result<Self, FrameError> {
        if body.len() > MAX_UNCOMPRESSED_PACKET {
            return Err(FrameError::PacketTooLarge { len: body.len() });
        }
        let start = scratch.len();
        let deflated = deflate(compress, body, scratch);
        let stream = scratch.get(start..).unwrap_or_default();
        let deflated = deflated.and_then(|()| {
            let (zlib_header, rest) = stream
                .split_first_chunk()
                .ok_or(FrameError::CompressionFailed)?;
            let (blocks, adler) = rest
                .split_last_chunk::<ADLER_BYTES>()
                .ok_or(FrameError::CompressionFailed)?;
            let longest = blocks.len() + HEADED_OVERHEAD_BYTES;
            check_body(longest)?;
            Ok(Self {
                zlib_header: *zlib_header,
                blocks: Bytes::copy_from_slice(blocks),
                adler: u32::from_be_bytes(*adler),
                len: body.len(),
            })
        });
        scratch.truncate(start);
        deflated
    }

    #[must_use]
    pub fn compressed_len(&self) -> usize {
        self.blocks.len()
    }

    fn adler_after(&self, head: &[u8]) -> u32 {
        let (low, high) = head.iter().fold((1, 0), |(low, high), &byte| {
            let low = (low + u64::from(byte)) % ADLER_MODULUS;
            (low, (high + low) % ADLER_MODULUS)
        });
        let body_low = u64::from(self.adler & 0xffff);
        let body_high = u64::from(self.adler >> 16);
        let shift = low + ADLER_MODULUS - 1;
        let body_len = self.len as u64 % ADLER_MODULUS;
        let high = (high + body_high + body_len * shift) % ADLER_MODULUS;
        let low = (body_low + shift) % ADLER_MODULUS;
        (high << 16 | low) as u32
    }
}

const PACKED: CompressionThreshold = CompressionThreshold(0);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub enum PackedForm {
    #[default]
    Frame,
    Packet,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackedPacket {
    bytes: Bytes,
    form: PackedForm,
    unpacked_len: usize,
    head: [u8; VarInt::MAX_SIZE],
}

impl PackedPacket {
    pub fn pack(
        packet: &[u8],
        form: PackedForm,
        encoder: &mut PacketEncoder,
    ) -> Result<Self, FrameError> {
        let bytes = match form {
            PackedForm::Frame => {
                encoder.clear();
                encoder.append_encoded(packet, PACKED)?;
                let frame = Bytes::copy_from_slice(encoder.framed());
                encoder.clear();
                frame
            }
            PackedForm::Packet => Bytes::copy_from_slice(packet),
        };
        let mut head = [0; VarInt::MAX_SIZE];
        for (head, &byte) in head.iter_mut().zip(packet) {
            *head = byte;
        }
        Ok(Self {
            bytes,
            form,
            unpacked_len: packet.len(),
            head,
        })
    }

    #[must_use]
    pub fn head(&self) -> [u8; VarInt::MAX_SIZE] {
        self.head
    }

    #[must_use]
    pub fn bytes(&self) -> &Bytes {
        &self.bytes
    }

    #[must_use]
    pub fn form(&self) -> PackedForm {
        self.form
    }

    #[must_use]
    pub fn unpacked_len(&self) -> usize {
        self.unpacked_len
    }
}

#[derive(Default)]
pub struct PacketUnpacker {
    inflater: Option<Decompress>,
    packet: Vec<u8>,
}

impl PacketUnpacker {
    pub fn unpack(&mut self, frame: &[u8]) -> Result<&[u8], FrameError> {
        let mut stream = frame;
        VarInt::decode(&mut stream).map_err(|_| FrameError::MalformedLength)?;
        let len = VarInt::decode(&mut stream).map_err(|_| FrameError::MalformedDataLength)?;
        let len = usize::try_from(len.0).map_err(|_| FrameError::MalformedDataLength)?;
        let inflater = self.inflater.get_or_insert_with(|| Decompress::new(true));
        self.packet.clear();
        inflate(stream, len, inflater, &mut self.packet)?;
        Ok(&self.packet)
    }

    #[must_use]
    pub fn capacity(&self) -> usize {
        self.packet.capacity()
    }
}

pub(crate) fn append_headed_frame(
    out: &mut Vec<u8>,
    head: &PacketHead,
    body: &DeflatedBody,
) -> Result<(), FrameError> {
    let head = head.bytes();
    let len = head.len() + body.len;
    if len > MAX_UNCOMPRESSED_PACKET {
        return Err(FrameError::PacketTooLarge { len });
    }
    let stream = body.zlib_header.len()
        + STORED_BLOCK_HEADER_BYTES
        + head.len()
        + body.blocks.len()
        + ADLER_BYTES;
    let frame_body = VarInt(len as i32).written_size() + stream;
    check_body(frame_body)?;
    let (prefix, width) = body_prefix(frame_body, Some(len));
    let [stored, stored_high] = (head.len() as u16).to_le_bytes();
    out.reserve(width + stream);
    out.extend_from_slice(prefix.get(..width).unwrap_or_default());
    out.extend_from_slice(&body.zlib_header);
    out.extend_from_slice(&[0, stored, stored_high, !stored, !stored_high]);
    out.extend_from_slice(head);
    out.extend_from_slice(&body.blocks);
    out.extend_from_slice(&body.adler_after(head).to_be_bytes());
    Ok(())
}

fn check_body(len: usize) -> Result<(), FrameError> {
    if len > MAX_FRAME_BODY {
        return Err(FrameError::FrameTooLarge { len });
    }
    Ok(())
}

type Prefix = ([u8; MAX_LENGTH_BYTES + MAX_DATA_LENGTH_BYTES], usize);

fn body_prefix(body: usize, data_length: Option<usize>) -> Prefix {
    let mut prefix = [0u8; MAX_LENGTH_BYTES + MAX_DATA_LENGTH_BYTES];
    let mut width = put_var_int(&mut prefix, 0, body);
    if let Some(data_length) = data_length {
        width = put_var_int(&mut prefix, width, data_length);
    }
    (prefix, width)
}

fn put_var_int(dst: &mut [u8], mut at: usize, mut value: usize) -> usize {
    loop {
        let low = (value & 0x7f) as u8;
        value >>= 7;
        let last = value == 0;
        if let Some(byte) = dst.get_mut(at) {
            *byte = if last { low } else { low | 0x80 };
        }
        at += 1;
        if last {
            return at;
        }
    }
}

fn insert_before_packet(buf: &mut Vec<u8>, start: usize, (prefix, width): Prefix) {
    let end = buf.len();
    buf.resize(end + width, 0);
    buf.copy_within(start..end, start + width);
    if let (Some(slot), Some(prefix)) = (buf.get_mut(start..start + width), prefix.get(..width)) {
        slot.copy_from_slice(prefix);
    }
}

pub fn split_frame(buf: &mut BytesMut) -> Result<Bytes, FrameError> {
    let mut length = 0usize;
    let mut width = 0;
    loop {
        let byte = *buf.get(width).ok_or(FrameError::IncompleteLength)?;
        length |= usize::from(byte & 0x7f) << (7 * width);
        width += 1;
        if byte & 0x80 == 0 {
            break;
        }
        if width == MAX_LENGTH_BYTES {
            return Err(FrameError::MalformedLength);
        }
    }
    if length == 0 {
        return Err(FrameError::ZeroLength);
    }
    let available = buf.len() - width;
    if available < length {
        return Err(FrameError::ShortBody {
            missing: length - available,
        });
    }
    buf.advance(width);
    Ok(buf.split_to(length).freeze())
}

pub fn decompress(
    frame: Bytes,
    threshold: CompressionThreshold,
    inflater: &mut Option<Decompress>,
) -> Result<Bytes, FrameError> {
    let Ok(threshold) = usize::try_from(threshold.0) else {
        return Ok(frame);
    };

    let mut rest = &frame[..];
    let declared = VarInt::decode(&mut rest).map_err(|_| FrameError::MalformedDataLength)?;
    let declared = usize::try_from(declared.0).map_err(|_| FrameError::MalformedDataLength)?;
    let width = frame.len() - rest.len();

    if declared == 0 {
        return Ok(frame.slice(width..));
    }
    if declared < threshold {
        return Err(FrameError::BelowThreshold {
            declared,
            threshold,
        });
    }
    if declared > MAX_UNCOMPRESSED_PACKET {
        return Err(FrameError::AboveMaximum { declared });
    }

    let inflater = inflater.get_or_insert_with(|| Decompress::new(true));
    let mut out = Vec::new();
    inflate(rest, declared, inflater, &mut out)?;
    Ok(Bytes::from(out))
}

fn inflate(
    input: &[u8],
    declared: usize,
    inflater: &mut Decompress,
    out: &mut Vec<u8>,
) -> Result<(), FrameError> {
    let start_in = inflater.total_in();
    let result = inflate_stream(input, declared, inflater, start_in, out);
    inflater.reset(true);
    result
}

fn inflate_stream(
    input: &[u8],
    declared: usize,
    inflater: &mut Decompress,
    start_in: u64,
    out: &mut Vec<u8>,
) -> Result<(), FrameError> {
    let step = input.len().saturating_mul(4).max(MIN_INFLATE_STEP);
    let consumed = |inflater: &Decompress| (inflater.total_in() - start_in) as usize;

    loop {
        let len = out.len();
        let remaining = declared - len;
        if remaining == 0 {
            return check_stream_end(
                input.get(consumed(inflater)..).unwrap_or_default(),
                inflater,
            );
        }

        let chunk = remaining.min(step.max(len));
        out.reserve_exact(chunk);
        out.resize(len + chunk, 0);

        let read = consumed(inflater);
        let out_before = inflater.total_out();
        let status = inflater.decompress(
            input.get(read..).unwrap_or_default(),
            out.get_mut(len..).unwrap_or_default(),
            FlushDecompress::None,
        );
        let produced = (inflater.total_out() - out_before) as usize;
        out.truncate(len + produced);
        let status = status.map_err(|_| FrameError::CorruptStream)?;

        let read_after = consumed(inflater);
        if status == Status::StreamEnd {
            return if out.len() < declared {
                Err(FrameError::ShortStream {
                    declared,
                    inflated: out.len(),
                })
            } else if read_after < input.len() {
                Err(FrameError::TrailingData)
            } else {
                Ok(())
            };
        }
        if produced == 0 && read_after == read {
            return Err(FrameError::CorruptStream);
        }
    }
}

fn check_stream_end(unread: &[u8], inflater: &mut Decompress) -> Result<(), FrameError> {
    let in_before = inflater.total_in();
    let out_before = inflater.total_out();
    let mut probe = [0u8; 1];
    let status = inflater
        .decompress(unread, &mut probe, FlushDecompress::None)
        .map_err(|_| FrameError::CorruptStream)?;
    let read = (inflater.total_in() - in_before) as usize;
    let produced = inflater.total_out() != out_before;

    match status {
        Status::StreamEnd if !produced && read == unread.len() => Ok(()),
        _ if produced || read < unread.len() => Err(FrameError::TrailingData),
        _ => Err(FrameError::CorruptStream),
    }
}

#[derive(Clone, Debug)]
pub struct PacketFrame {
    pub id: i32,
    pub body: Bytes,
}

pub const MAX_SOURCES_WITHOUT_OUTPUT: u32 = 64;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Translated {
    Unchanged,
    Written,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum PacketLife {
    Dispatch,
    Held,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Subjects {
    Any,
    Players,
    Introduced,
}

#[non_exhaustive]
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum CloseClass {
    Protocol,
    Timeout,
    Internal,
}

#[non_exhaustive]
#[derive(Copy, Clone, PartialEq, Eq, Debug, Error)]
pub enum FaultKind {
    #[error("the packet does not decode")]
    Malformed,
    #[error("no rule translates the packet")]
    Unsupported,
    #[error("an id has no target id")]
    MissingMapping,
    #[error("a budget is spent")]
    Budget,
    #[error("the packet is not valid in this state")]
    InvalidState,
    #[error("a translation table is broken")]
    Internal,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Error)]
#[error("the frame transform failed on packet {id}: {kind}")]
pub struct TransformFault {
    pub id: i32,
    pub kind: FaultKind,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PreparedPart {
    Frame { frame: Bytes, id: i32 },
    Records(Bytes),
    Fact(Bytes),
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Error)]
pub enum Budget {
    #[error("an output packet does not fit in a frame: {0}")]
    Output(FrameError),
    #[error("{count} source frames in a row gave no output")]
    Sources { count: u32 },
}

pub trait FrameTransform: Clone + 'static {
    type Buffers: Default + Send;

    type SharedForm: Eq + Clone + core::fmt::Debug + Send;

    type Tally: Copy + Default + core::fmt::Debug + Send;

    type InboundFact: Send + 'static;

    fn capacity(buffers: &Self::Buffers) -> usize;

    fn inbound(
        &mut self,
        frame: &PacketFrame,
        out: &mut Vec<PacketFrame>,
        buffers: &mut Self::Buffers,
    ) -> Result<Translated, TransformFault>;

    fn outbound(
        &mut self,
        packet: &[u8],
        subjects: Subjects,
        records: &mut BytesMut,
        buffers: &mut Self::Buffers,
    ) -> Result<Translated, TransformFault>;

    fn frame(
        &mut self,
        packet: &[u8],
        records: &mut BytesMut,
        buffers: &mut Self::Buffers,
    ) -> Result<Translated, TransformFault>;

    fn records_form(&self) -> Option<Self::SharedForm> {
        None
    }

    fn subjects(_records: &[u8]) -> Subjects {
        Subjects::Any
    }

    fn shares_records(&self, _records: &[u8], _subjects: Subjects) -> bool {
        false
    }

    fn shared_form(&self, _packet: &[u8]) -> Option<Self::SharedForm> {
        None
    }

    fn run_form(&self, _run: &[u8], _subjects: Subjects) -> Option<Self::SharedForm> {
        None
    }

    fn translates(_form: &Self::SharedForm) -> bool {
        false
    }

    fn tally(&self) -> Self::Tally {
        Self::Tally::default()
    }

    fn tally_since(&self, _before: &Self::Tally) -> Self::Tally {
        Self::Tally::default()
    }

    fn add_tally(&mut self, _change: &Self::Tally) {}

    fn set_tally(&mut self, _tally: &Self::Tally) {}

    fn take_inbound_fact(&mut self) -> Option<Self::InboundFact> {
        None
    }

    fn apply_inbound_fact(&mut self, _fact: Self::InboundFact) {}

    fn take_outbound_fact(&mut self) -> Option<Bytes> {
        None
    }

    fn apply_outbound_fact(&mut self, _fact: Bytes) -> Result<(), TransformFault> {
        Ok(())
    }

    fn connection_packet<'a>(
        &'a mut self,
        state: ConnectionState,
        native: &'a [u8],
        buffers: &'a mut Self::Buffers,
    ) -> &'a [u8];
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub struct Identity;

impl FrameTransform for Identity {
    type Buffers = ();

    type SharedForm = ();

    type Tally = ();

    type InboundFact = ();

    #[inline]
    fn capacity((): &()) -> usize {
        0
    }

    #[inline]
    fn inbound(
        &mut self,
        _frame: &PacketFrame,
        _out: &mut Vec<PacketFrame>,
        (): &mut (),
    ) -> Result<Translated, TransformFault> {
        Ok(Translated::Unchanged)
    }

    #[inline]
    fn outbound(
        &mut self,
        _packet: &[u8],
        _subjects: Subjects,
        _records: &mut BytesMut,
        (): &mut (),
    ) -> Result<Translated, TransformFault> {
        Ok(Translated::Unchanged)
    }

    #[inline]
    fn frame(
        &mut self,
        _packet: &[u8],
        _records: &mut BytesMut,
        (): &mut (),
    ) -> Result<Translated, TransformFault> {
        Ok(Translated::Unchanged)
    }

    #[inline]
    fn shared_form(&self, _packet: &[u8]) -> Option<()> {
        Some(())
    }

    #[inline]
    fn run_form(&self, _run: &[u8], _subjects: Subjects) -> Option<()> {
        Some(())
    }

    #[inline]
    fn connection_packet<'a>(
        &'a mut self,
        _state: ConnectionState,
        native: &'a [u8],
        (): &'a mut (),
    ) -> &'a [u8] {
        native
    }
}

pub trait TransformSelector: Clone + Send + Sync + 'static {
    type Transform: FrameTransform + Send;

    fn select(&self, profile: &'static EndpointProfile) -> Option<Self::Transform>;

    fn oldest(&self) -> &'static EndpointProfile;
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use flate2::Compression;
    use flate2::read::ZlibDecoder;
    use flate2::write::ZlibEncoder;
    use mcrs_test_alloc::{CountingAllocator, allocations};
    use rand::rngs::StdRng;
    use rand::{RngExt, SeedableRng};

    use super::*;
    use crate::Encode;
    use crate::VarInt;

    #[global_allocator]
    static GLOBAL: CountingAllocator = CountingAllocator;

    fn zlib(data: &[u8]) -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    fn var_int(value: i32) -> Vec<u8> {
        let mut out = Vec::new();
        VarInt(value).encode(&mut out).unwrap();
        out
    }

    fn pattern(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i * 7 % 251) as u8).collect()
    }

    fn compressed_frame(declared: i32, stream: &[u8]) -> Bytes {
        let mut frame = var_int(declared);
        frame.extend_from_slice(stream);
        Bytes::from(frame)
    }

    fn uncompressed_frame(rest: &[u8]) -> Bytes {
        let mut frame = vec![0x00];
        frame.extend_from_slice(rest);
        Bytes::from(frame)
    }

    fn framed(body: &[u8]) -> BytesMut {
        let mut buf = BytesMut::from(&var_int(body.len() as i32)[..]);
        buf.extend_from_slice(body);
        buf
    }

    #[test]
    fn each_call_splits_off_one_frame_by_the_bytes_its_length_took() {
        let two = [&framed(&[1, 2, 3])[..], &framed(&[4, 5])[..]].concat();
        let cases: [(&[u8], &[&[u8]]); 3] = [
            (&[1, 0x2A], &[&[0x2A]]),
            (&[0x81, 0x80, 0x00, 0x2A], &[&[0x2A]]),
            (&two, &[&[1, 2, 3], &[4, 5]]),
        ];
        for (input, frames) in cases {
            let mut buf = BytesMut::from(input);
            for frame in frames {
                assert_eq!(&split_frame(&mut buf).unwrap()[..], *frame, "{input:?}");
            }
            assert!(buf.is_empty(), "{input:?}");
        }
    }

    #[test]
    fn the_buffer_is_untouched_unless_a_frame_is_returned() {
        let cases: [&[u8]; 6] = [
            &[],
            &[0x80],
            &[0x80, 0x80],
            &[0x80, 0x80, 0x80, 7],
            &[0x00, 7],
            &[5, 1, 2],
        ];
        for case in cases {
            let mut buf = BytesMut::from(case);
            assert!(split_frame(&mut buf).is_err(), "{case:?}");
            assert_eq!(&buf[..], case);
        }
    }

    #[test]
    fn a_declared_size_at_the_maximum_is_accepted_and_one_past_it_refused() {
        let threshold = CompressionThreshold(256);
        let two_megabytes = vec![0u8; 2_097_152];
        let frame = compressed_frame(2_097_152, &zlib(&two_megabytes));
        assert_eq!(
            decompress(frame, threshold, &mut None),
            Ok(Bytes::from(two_megabytes))
        );

        let mut inflater = None;
        let frame = compressed_frame(MAX_UNCOMPRESSED_PACKET as i32 + 1, &zlib(&[0; 16]));
        assert_eq!(
            decompress(frame, threshold, &mut inflater),
            Err(FrameError::AboveMaximum {
                declared: MAX_UNCOMPRESSED_PACKET + 1
            })
        );
        assert!(inflater.is_none());
    }

    #[test]
    fn a_malformed_or_oversized_declared_size_is_refused_before_inflating() {
        let stream = zlib(&[0; 16]);
        let cases = [
            (
                compressed_frame(-1, &stream),
                FrameError::MalformedDataLength,
            ),
            (Bytes::from_static(&[0x80]), FrameError::MalformedDataLength),
            (Bytes::new(), FrameError::MalformedDataLength),
            (
                Bytes::from_static(&[0xFF; 6]),
                FrameError::MalformedDataLength,
            ),
            (
                compressed_frame(i32::MAX, &stream),
                FrameError::AboveMaximum {
                    declared: i32::MAX as usize,
                },
            ),
        ];
        for (frame, error) in cases {
            let mut inflater = None;
            assert_eq!(
                decompress(frame, CompressionThreshold(64), &mut inflater),
                Err(error)
            );
            assert!(inflater.is_none(), "{error:?} created an inflater");
        }
    }

    #[test]
    fn a_padded_data_length_is_read_by_its_bytes() {
        let threshold = CompressionThreshold(1);
        let mut inflater = None;
        for padding in [&[0x80, 0x00][..], &[0x80, 0x80, 0x00][..]] {
            let mut frame = padding.to_vec();
            frame.extend_from_slice(&[9, 9, 9]);
            assert_eq!(
                decompress(Bytes::from(frame), threshold, &mut inflater),
                Ok(Bytes::from_static(&[9, 9, 9]))
            );
        }

        let data = pattern(10);
        let mut frame = vec![0x8A, 0x00];
        frame.extend_from_slice(&zlib(&data));
        assert_eq!(
            decompress(Bytes::from(frame), threshold, &mut inflater),
            Ok(Bytes::from(data))
        );
    }

    #[test]
    fn the_inflater_is_usable_after_a_refused_frame() {
        let threshold = CompressionThreshold(1);
        let mut truncated = zlib(&pattern(10));
        truncated.truncate(truncated.len() - 2);
        let mut trailing = zlib(&pattern(10));
        trailing.push(0);
        let refused = [
            compressed_frame(20, &zlib(&pattern(10))),
            compressed_frame(10, &zlib(&pattern(20))),
            compressed_frame(10, &trailing),
            compressed_frame(10, &[0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x01]),
            compressed_frame(10, &truncated),
        ];

        let mut inflater = None;
        for frame in refused {
            assert!(decompress(frame, threshold, &mut inflater).is_err());
            let data = pattern(300);
            let valid = compressed_frame(300, &zlib(&data));
            assert_eq!(
                decompress(valid, threshold, &mut inflater),
                Ok(Bytes::from(data))
            );
        }
        assert!(inflater.is_some());
    }

    #[test]
    fn a_small_frame_declaring_the_maximum_does_not_reserve_it() {
        let input = zlib(&pattern(10));
        let mut inflater = Decompress::new(true);
        let mut out = Vec::new();
        assert_eq!(
            inflate(&input, MAX_UNCOMPRESSED_PACKET, &mut inflater, &mut out),
            Err(FrameError::ShortStream {
                declared: MAX_UNCOMPRESSED_PACKET,
                inflated: 10
            })
        );
        assert!(out.capacity() < 1 << 20, "capacity {}", out.capacity());
    }

    fn written(packet: &[u8], threshold: i32) -> BytesMut {
        let mut framed = Vec::new();
        append_frame(
            &mut framed,
            packet,
            CompressionThreshold(threshold),
            &mut None,
        )
        .unwrap();
        BytesMut::from(&framed[..])
    }

    fn refused(packet: &[u8], threshold: i32) -> FrameError {
        let mut framed = b"kept".to_vec();
        let error = append_frame(
            &mut framed,
            packet,
            CompressionThreshold(threshold),
            &mut None,
        )
        .unwrap_err();
        assert_eq!(framed, b"kept");
        error
    }

    fn read_back(buf: &mut BytesMut, threshold: i32) -> Result<Bytes, FrameError> {
        let frame = split_frame(buf)?;
        decompress(frame, CompressionThreshold(threshold), &mut None)
    }

    fn data_length(frame: &Bytes) -> usize {
        let mut rest = &frame[..];
        VarInt::decode(&mut rest).unwrap().0 as usize
    }

    #[test]
    fn a_packet_becomes_a_frame_and_reads_back_with_compression_off() {
        let packet = pattern(300);
        let mut buf = written(&packet, -1);
        assert_eq!(&buf[..2], &[0xAC, 0x02]);
        assert_eq!(&buf[2..], &packet[..]);
        assert_eq!(read_back(&mut buf, -1), Ok(Bytes::from(packet)));
        assert!(buf.is_empty());
    }

    #[derive(Clone, Copy, Debug)]
    enum Direction {
        Write,
        ReadCompressed,
        ReadUncompressed,
    }

    #[derive(Clone, Copy, Debug)]
    enum Outcome {
        Uncompressed,
        Compressed,
        Accepted,
        Refused(FrameError),
    }

    #[test]
    fn every_rule_holds_at_its_boundary_in_both_directions() {
        use Direction::*;
        use Outcome::*;

        let below = |declared, threshold| {
            Refused(FrameError::BelowThreshold {
                declared,
                threshold,
            })
        };
        let rows = [
            (Write, 1, 0, Refused(FrameError::EmptyPacket)),
            (Write, 1, 1, Compressed),
            (Write, 1, 2, Compressed),
            (ReadCompressed, 1, 0, Uncompressed),
            (ReadCompressed, 1, 1, Accepted),
            (ReadCompressed, 1, 2, Accepted),
            (ReadUncompressed, 1, 0, Accepted),
            (ReadUncompressed, 1, 1, Accepted),
            (ReadUncompressed, 1, 2, Accepted),
            (Write, 64, 63, Uncompressed),
            (Write, 64, 64, Compressed),
            (Write, 64, 65, Compressed),
            (ReadCompressed, 64, 63, below(63, 64)),
            (ReadCompressed, 64, 64, Accepted),
            (ReadCompressed, 64, 65, Accepted),
            (ReadUncompressed, 64, 63, Accepted),
            (ReadUncompressed, 64, 64, Accepted),
            (ReadUncompressed, 64, 65, Accepted),
            (Write, 256, 255, Uncompressed),
            (Write, 256, 256, Compressed),
            (Write, 256, 257, Compressed),
            (ReadCompressed, 256, 255, below(255, 256)),
            (ReadCompressed, 256, 256, Accepted),
            (ReadCompressed, 256, 257, Accepted),
            (ReadUncompressed, 256, 255, Accepted),
            (ReadUncompressed, 256, 256, Accepted),
            (ReadUncompressed, 256, 257, Accepted),
            (ReadUncompressed, 1, 100_000, Accepted),
            (ReadUncompressed, 64, 100_000, Accepted),
            (ReadUncompressed, 256, 100_000, Accepted),
        ];

        for (direction, threshold, size, outcome) in rows {
            let context = format!("{direction:?} threshold {threshold} size {size}");
            let packet = pattern(size);
            match (direction, outcome) {
                (Write, Refused(error)) => {
                    assert_eq!(refused(&packet, threshold), error, "{context}");
                }
                (Write, Uncompressed | Compressed) => {
                    let mut buf = written(&packet, threshold);
                    let frame = split_frame(&mut buf.clone()).unwrap();
                    let expected = if matches!(outcome, Compressed) {
                        size
                    } else {
                        0
                    };
                    assert_eq!(data_length(&frame), expected, "{context}");
                    if matches!(outcome, Compressed) {
                        let width = VarInt(size as i32).written_size();
                        assert_eq!(frame[width], 0x78, "{context}");
                    }
                    assert_eq!(
                        read_back(&mut buf, threshold),
                        Ok(Bytes::from(packet)),
                        "{context}"
                    );
                    assert!(buf.is_empty(), "{context}");
                }
                (ReadCompressed, _) => {
                    let stream = zlib(&packet);
                    let frame = compressed_frame(size as i32, &stream);
                    let expected = match outcome {
                        Accepted => Ok(Bytes::from(packet)),
                        Uncompressed => Ok(Bytes::from(stream)),
                        Refused(error) => Err(error),
                        Compressed => panic!("{context}"),
                    };
                    let result = decompress(frame, CompressionThreshold(threshold), &mut None);
                    assert_eq!(result, expected, "{context}");
                }
                (ReadUncompressed, Accepted) => {
                    let mut inflater = None;
                    let result = decompress(
                        uncompressed_frame(&packet),
                        CompressionThreshold(threshold),
                        &mut inflater,
                    );
                    assert_eq!(result, Ok(Bytes::from(packet)), "{context}");
                    assert!(inflater.is_none(), "{context}");
                }
                _ => panic!("{context}"),
            }
        }
    }

    fn incompressible(len: usize) -> Vec<u8> {
        let mut bytes = vec![0u8; len];
        StdRng::seed_from_u64(0x9E37_79B9_7F4A_7C15).fill(&mut bytes[..]);
        bytes
    }

    #[test]
    fn the_frame_and_packet_limits_hold_on_write() {
        let off = -1;
        let largest_body = vec![0xA5; MAX_FRAME_BODY];
        let mut buf = written(&largest_body, off);
        assert_eq!(&buf[..3], &[0xFF, 0xFF, 0x7F]);
        assert_eq!(read_back(&mut buf, off), Ok(Bytes::from(largest_body)));

        assert_eq!(
            refused(&vec![0xA5; MAX_FRAME_BODY + 1], off),
            FrameError::FrameTooLarge {
                len: MAX_FRAME_BODY + 1
            }
        );

        let on = 256;
        let at_maximum = vec![0u8; MAX_UNCOMPRESSED_PACKET];
        let mut buf = written(&at_maximum, on);
        let inflated = read_back(&mut buf, on).unwrap();
        assert_eq!(inflated.len(), MAX_UNCOMPRESSED_PACKET);
        assert!(inflated.iter().all(|&byte| byte == 0));

        assert_eq!(
            refused(&vec![0u8; MAX_UNCOMPRESSED_PACKET + 1], on),
            FrameError::PacketTooLarge {
                len: MAX_UNCOMPRESSED_PACKET + 1
            }
        );

        let above_every_packet = 3_000_000;
        let fits = vec![0xA5; MAX_FRAME_BODY - 1];
        let mut buf = written(&fits, above_every_packet);
        assert_eq!(
            read_back(&mut buf, above_every_packet),
            Ok(Bytes::from(fits))
        );

        let too_long_by_the_data_length = vec![0xA5; MAX_FRAME_BODY];
        assert_eq!(
            refused(&too_long_by_the_data_length, above_every_packet),
            FrameError::FrameTooLarge {
                len: MAX_FRAME_BODY + 1
            }
        );

        assert!(matches!(
            refused(&incompressible(MAX_FRAME_BODY + 1), on),
            FrameError::FrameTooLarge { len } if len > MAX_FRAME_BODY
        ));
    }

    #[test]
    fn the_compressor_is_created_on_first_use_and_reused() {
        let mut compress = None;
        let mut framed = Vec::new();
        for (threshold, size) in [(-1, 300), (256, 255)] {
            let threshold = CompressionThreshold(threshold);
            append_frame(&mut framed, &pattern(size), threshold, &mut compress).unwrap();
            assert!(compress.is_none(), "{threshold:?}, size {size}");
        }

        for packet in [incompressible(20_000), pattern(700)] {
            framed.clear();
            let first = compress.is_none();
            let before = allocations();
            append_frame(
                &mut framed,
                &packet,
                CompressionThreshold(256),
                &mut compress,
            )
            .unwrap();
            assert_eq!(allocations() > before, first, "size {}", packet.len());
            let mut framed = BytesMut::from(&framed[..]);
            assert_eq!(framed, written(&packet, 256));
            assert_eq!(read_back(&mut framed, 256), Ok(Bytes::from(packet)));
        }
    }

    fn prefix_width(frame: &[u8]) -> usize {
        frame.iter().position(|byte| byte & 0x80 == 0).unwrap() + 1
    }

    #[test]
    fn the_length_prefix_is_as_short_as_its_value_allows() {
        let bodies = [(127, 1), (128, 2), (16_383, 2), (16_384, 3)];
        for (body, width) in bodies {
            let off = written(&pattern(body), -1);
            assert_eq!(prefix_width(&off), width, "off, body {body}");
            assert_eq!(off.len(), body + width, "off, body {body}");

            let uncompressed_by_threshold = written(&pattern(body - 1), 3_000_000);
            assert_eq!(
                prefix_width(&uncompressed_by_threshold),
                width,
                "below the threshold, body {body}"
            );
            assert_eq!(
                uncompressed_by_threshold.len(),
                body + width,
                "below the threshold, body {body}"
            );
        }
    }

    const SWITCH_AFTER_FRAME: usize = 1;

    fn five_frame_stream() -> (Vec<u8>, Vec<Bytes>) {
        let sizes_and_thresholds = [(20, -1), (60, -1), (100, 256), (400, 256), (1000, 256)];
        let mut stream = Vec::new();
        let mut compress = None;
        let mut packets = Vec::new();
        for (index, (size, threshold)) in sizes_and_thresholds.into_iter().enumerate() {
            let mut packet = pattern(size);
            packet[0] = index as u8;
            append_frame(
                &mut stream,
                &packet,
                CompressionThreshold(threshold),
                &mut compress,
            )
            .unwrap();
            packets.push(Bytes::from(packet));
        }
        (stream, packets)
    }

    fn cut<'a>(stream: &'a [u8], offsets: &[usize]) -> Vec<&'a [u8]> {
        let mut parts = Vec::new();
        let mut from = 0;
        for &offset in offsets {
            parts.push(&stream[from..offset]);
            from = offset;
        }
        parts.push(&stream[from..]);
        parts
    }

    fn decode_in_parts(parts: &[&[u8]]) -> Result<Vec<Bytes>, String> {
        let mut buf = BytesMut::new();
        let mut threshold = CompressionThreshold(-1);
        let mut inflater = None;
        let mut packets = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            buf.extend_from_slice(part);
            loop {
                let before = buf.clone();
                match split_frame(&mut buf) {
                    Ok(frame) => {
                        let packet = decompress(frame, threshold, &mut inflater)
                            .map_err(|error| format!("part {index}: {error:?}"))?;
                        packets.push(packet);
                        if packets.len() == SWITCH_AFTER_FRAME + 1 {
                            threshold = CompressionThreshold(256);
                        }
                    }
                    Err(error) if error.is_incomplete() => {
                        if buf != before {
                            return Err(format!("part {index}: {error:?} changed the buffer"));
                        }
                        break;
                    }
                    Err(error) => return Err(format!("part {index}: {error:?}")),
                }
            }
        }
        if !buf.is_empty() {
            return Err(format!("{} bytes left over", buf.len()));
        }
        Ok(packets)
    }

    #[test]
    fn a_frame_of_a_shared_body_inflates_to_the_packet_of_each_head() {
        let threshold = CompressionThreshold(256);
        let mut compress = None;
        let mut scratch = b"kept".to_vec();
        for size in [250, 256, 700, 70_000, 200_000] {
            for body in [pattern(size), incompressible(size), vec![0xFF; size]] {
                let deflated = DeflatedBody::deflate(&body, &mut scratch, &mut compress).unwrap();
                assert_eq!(scratch, b"kept");
                for (index, width) in [
                    (0, 1),
                    (127, 1),
                    (128, 2),
                    (16_384, 3),
                    (2_097_152, 4),
                    (i32::MAX, 5),
                    (-1, 5),
                ] {
                    let head = PacketHead::new(200, VarInt(index));
                    let packet = [&var_int(200)[..], &var_int(index), &body].concat();
                    assert_eq!(head.bytes().len(), 2 + width);

                    let mut framed = Vec::new();
                    append_headed_frame(&mut framed, &head, &deflated).unwrap();
                    let mut framed = BytesMut::from(&framed[..]);
                    let frame = split_frame(&mut framed).unwrap();
                    assert!(framed.is_empty());
                    if packet.len() >= 256 {
                        assert_eq!(
                            decompress(frame.clone(), threshold, &mut None),
                            Ok(Bytes::from(packet.clone())),
                            "size {size} index {index}"
                        );
                    }

                    let mut stream = &frame[..];
                    assert_eq!(
                        VarInt::decode(&mut stream).unwrap().0 as usize,
                        packet.len()
                    );
                    let mut inflated = Vec::new();
                    ZlibDecoder::new(stream).read_to_end(&mut inflated).unwrap();
                    assert_eq!(inflated, packet, "size {size} index {index}");
                }
            }
        }
    }

    #[test]
    fn a_stream_cut_anywhere_decodes_to_the_same_frames() {
        let (stream, packets) = five_frame_stream();

        assert_eq!(decode_in_parts(&[&stream]), Ok(packets.clone()));

        for offset in 1..stream.len() {
            assert_eq!(
                decode_in_parts(&cut(&stream, &[offset])),
                Ok(packets.clone()),
                "cut at {offset} of {}",
                stream.len()
            );
        }
    }
}
