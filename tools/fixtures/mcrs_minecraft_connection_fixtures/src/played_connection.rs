use std::future::ready;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};

use bytes::{Bytes, BytesMut};
use mcrs_minecraft_network::packet_io::{PacketIo, WriteStep, Writing};
use mcrs_minecraft_network::{Framing, Inbound, InboundSender, Peer, RawConnection};
use mcrs_minecraft_protocol::frame::{FrameError, FrameTransform, PacketFrame};
use mcrs_minecraft_protocol::{CompressionThreshold, EndpointProfile, PacketDecoder};
use tokio::io::{AsyncReadExt, DuplexStream};
use tokio::runtime::Runtime;
use tokio::task::unconstrained;

pub struct PlayedConnection<T: FrameTransform> {
    pub raw: RawConnection<T>,
    pub sent: SentBatches<T>,
    pub inbound: InboundSender,
}

impl<T: FrameTransform + Default> PlayedConnection<T> {
    pub fn new(inbound: Inbound, profile: &'static EndpointProfile) -> io::Result<Self> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()?;
        let (stream, peer) = tokio::io::duplex(usize::MAX);
        let parts = PacketIo::new(stream).into_parts(
            Peer::Known(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))),
            profile,
            inbound,
            T::default(),
            None,
            Framing::default(),
        );
        Ok(Self {
            raw: parts.connection,
            sent: SentBatches {
                writing: parts.writing,
                peer,
                runtime,
            },
            inbound: parts.reading.sender,
        })
    }
}

pub struct SentBatches<T: FrameTransform> {
    writing: Writing<DuplexStream, T>,
    peer: DuplexStream,
    runtime: Runtime,
}

impl<T: FrameTransform> SentBatches<T> {
    pub fn frames(&mut self) -> Result<Vec<PacketFrame>, FrameError> {
        let mut decoder = PacketDecoder::new();
        for batch in self {
            decoder.queue_bytes(BytesMut::from(batch));
        }
        std::iter::from_fn(|| {
            decoder
                .try_next_packet(CompressionThreshold::default())
                .transpose()
        })
        .collect()
    }
}

impl<T: FrameTransform> Iterator for SentBatches<T> {
    type Item = Bytes;

    fn next(&mut self) -> Option<Bytes> {
        let Self {
            writing,
            peer,
            runtime,
        } = self;
        runtime.block_on(unconstrained(async {
            loop {
                let step = writing.advance().await;
                let mut sent = BytesMut::new();
                while tokio::select! {
                    biased;
                    read = peer.read_buf(&mut sent) => read.is_ok_and(|read| read != 0),
                    () = ready(()) => false,
                } {}
                if !sent.is_empty() {
                    return Some(sent.freeze());
                }
                if step != Ok(WriteStep::Written) {
                    return None;
                }
            }
        }))
    }
}
