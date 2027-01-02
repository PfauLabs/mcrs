use anyhow::{Context, bail, ensure};
use bytes::BytesMut;
use flate2::{Decompress, FlushDecompress};
use mcrs_minecraft_protocol::CompressionThreshold;
use mcrs_minecraft_protocol::frame::{MAX_UNCOMPRESSED_PACKET, split_frame};
use mcrs_minecraft_wire::{Decode, VarInt};
use tokio::io::AsyncReadExt;

use crate::heads::{HEAD_BYTES, Heads};
use crate::link::ShapedRead;

const READ_BYTES: usize = 32 * 1024;
const LEAST_SPARE: usize = 4 * 1024;

#[derive(Clone, Copy)]
pub(crate) struct Wanted {
    pub id: i32,
    pub payload: usize,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Arrived<'a> {
    pub id: i32,
    pub len: usize,
    pub head: &'a [u8],
}

pub(crate) struct Inbox {
    bytes: BytesMut,
    is_compressed: bool,
    inflater: Decompress,
    packet: Vec<u8>,
}

impl Inbox {
    pub fn new(threshold: CompressionThreshold) -> Self {
        Self {
            bytes: BytesMut::new(),
            is_compressed: threshold.is_on(),
            inflater: Decompress::new(true),
            packet: Vec::new(),
        }
    }

    pub async fn fill(&mut self, reader: &mut ShapedRead) -> anyhow::Result<()> {
        if self.bytes.capacity() - self.bytes.len() < LEAST_SPARE {
            self.bytes.reserve(READ_BYTES);
        }
        let read = reader.read_buf(&mut self.bytes).await?;
        ensure!(read > 0, "the server closed the connection");
        Ok(())
    }

    pub fn next(
        &mut self,
        heads: &Heads,
        wanted: impl FnOnce(i32) -> Wanted,
    ) -> anyhow::Result<Option<Arrived<'_>>> {
        let frame = match split_frame(&mut self.bytes) {
            Ok(frame) => frame,
            Err(error) if error.is_incomplete() => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let mut body = &frame[..];
        let declared = if self.is_compressed {
            VarInt::decode(&mut body)?.0
        } else {
            0
        };
        let is_deflated = declared != 0;
        let len = if is_deflated {
            usize::try_from(declared)?
        } else {
            body.len()
        };
        ensure!(len <= MAX_UNCOMPRESSED_PACKET, "a packet of {len} bytes");
        self.packet.clear();
        let is_known = is_deflated && heads.read(body, &mut self.packet);
        if !is_known {
            self.inflater.reset(true);
            let upto = len.min(HEAD_BYTES);
            take(
                &mut self.inflater,
                &mut self.packet,
                body,
                is_deflated,
                upto,
            )?;
            if is_deflated {
                heads.keep(body, &self.packet);
            }
        }
        let mut peeked = &self.packet[..];
        let wire_id = VarInt::decode(&mut peeked)
            .context("a packet without an id")?
            .0;
        let id_len = self.packet.len() - peeked.len();
        let wanted = wanted(wire_id);
        let end = id_len.saturating_add(wanted.payload).min(len);
        if is_known && end > self.packet.len() {
            self.inflater.reset(true);
            self.packet.clear();
        }
        take(&mut self.inflater, &mut self.packet, body, is_deflated, end)?;
        Ok(Some(Arrived {
            id: wanted.id,
            len: len - id_len,
            head: self.packet.get(id_len..end).unwrap_or_default(),
        }))
    }
}

fn take(
    inflater: &mut Decompress,
    packet: &mut Vec<u8>,
    body: &[u8],
    is_deflated: bool,
    upto: usize,
) -> anyhow::Result<()> {
    let mut filled = packet.len();
    if upto <= filled {
        return Ok(());
    }
    if !is_deflated {
        packet.extend_from_slice(body.get(filled..upto).context("a short packet")?);
        return Ok(());
    }
    packet.resize(upto, 0);
    while filled < upto {
        let consumed = usize::try_from(inflater.total_in())?;
        let input = body.get(consumed..).unwrap_or_default();
        let output = packet.get_mut(filled..).unwrap_or_default();
        inflater.decompress(input, output, FlushDecompress::None)?;
        let produced = usize::try_from(inflater.total_out())?;
        if produced == filled && usize::try_from(inflater.total_in())? == consumed {
            bail!("a compressed packet ends early");
        }
        filled = produced;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_protocol::frame::PacketHead;
    use mcrs_minecraft_protocol::{PacketDecoder, PacketEncoder};

    use super::*;

    fn packet(id: u8, len: usize) -> Vec<u8> {
        let mut packet: Vec<u8> = (0..len).map(|at| (at * at % 251) as u8).collect();
        packet[0] = id;
        packet
    }

    #[test]
    fn a_head_is_the_start_of_what_the_full_decoder_reads() {
        const ID: u8 = 0x2a;
        let mut table = Vec::new();
        for threshold in [-1, 256] {
            for len in [1, 5, 16, 255, 256, 300, 70_000] {
                table.push((threshold, len, false));
            }
        }
        table.push((256, 9_000, true));
        for (threshold, len, is_headed) in table {
            let threshold = CompressionThreshold(threshold);
            let mut encoder = PacketEncoder::new();
            if is_headed {
                let body = encoder.deflate_body(&packet(7, len)).unwrap();
                let head = PacketHead::new(i32::from(ID), VarInt(300));
                encoder.append_headed(&head, &body).unwrap();
            } else {
                encoder.append_encoded(&packet(ID, len), threshold).unwrap();
            }
            let mut full = PacketDecoder::new();
            full.queue_bytes(BytesMut::from(encoder.framed()));
            let whole = full.try_next_packet(threshold).unwrap().unwrap();
            let heads = Heads::default();
            for payload in [0, 1, 8, 12, 40, usize::MAX] {
                let mut inbox = Inbox::new(threshold);
                inbox.bytes.extend_from_slice(encoder.framed());
                inbox.bytes.extend_from_slice(encoder.framed());
                for _ in 0..2 {
                    let arrived = inbox.next(&heads, |id| Wanted { id, payload }).unwrap();
                    let expected = Arrived {
                        id: whole.id,
                        len: whole.body.len(),
                        head: &whole.body[..payload.min(whole.body.len())],
                    };
                    assert_eq!(arrived, Some(expected), "{threshold:?} {len} {payload}");
                }
                assert_eq!(
                    inbox.next(&heads, |id| Wanted { id, payload }).unwrap(),
                    None
                );
            }
        }
    }
}
