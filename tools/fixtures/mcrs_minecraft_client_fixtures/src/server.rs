use anyhow::Context as _;
use bytes::BytesMut;
use mcrs_minecraft_protocol::client_information::ClientInformation;
use mcrs_minecraft_protocol::configuration::ClientboundFinishConfiguration;
use mcrs_minecraft_protocol::configuration::ServerboundClientInformation as ConfigurationClientInformation;
use mcrs_minecraft_protocol::decode::PacketDecoder;
use mcrs_minecraft_protocol::frame::PacketFrame;
use mcrs_minecraft_protocol::login::GameProfile;
use mcrs_minecraft_protocol::login::{ClientboundLoginFinished, OptionFlags};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{CompressionThreshold, Packet, PacketEncoder};
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundClientInformation;
use mcrs_minecraft_wire::{Bounded, Decode, Encode};
use std::borrow::Cow;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

pub struct Server {
    stream: TcpStream,
    decoder: PacketDecoder,
}

impl Server {
    pub fn log_in(listener: &TcpListener) -> anyhow::Result<Self> {
        let (stream, _) = listener.accept()?;
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        let mut server = Self {
            stream,
            decoder: PacketDecoder::new(),
        };
        let _handshake = server.next_frame()?;
        let _hello = server.next_frame()?;
        server.send(&ClientboundLoginFinished {
            profile: GameProfile {
                id: Uuid::nil(),
                username: Bounded("Steve"),
                properties: Cow::default(),
            },
            session_id: Uuid::nil(),
            options: OptionFlags::new(),
        })?;
        Ok(server)
    }

    pub fn join(listener: &TcpListener) -> anyhow::Result<(Self, PacketFrame)> {
        let mut server = Self::log_in(listener)?;
        let _acknowledged = server.next_frame()?;
        let _brand = server.next_frame()?;
        let _mod_list = server.next_frame()?;
        let information = server.next_frame()?;
        assert_eq!(
            information.id,
            ConfigurationClientInformation::ID,
            "the configuration starts with the client information"
        );
        server.send(&ClientboundFinishConfiguration)?;
        Ok((server, information))
    }

    pub fn send<P: Encode + Packet>(&mut self, packet: &P) -> anyhow::Result<()> {
        let mut encoder = PacketEncoder::new();
        encoder.append_packet(packet, CompressionThreshold::default())?;
        self.stream.write_all(&encoder.take())?;
        Ok(())
    }

    pub fn next_frame(&mut self) -> anyhow::Result<PacketFrame> {
        loop {
            if let Some(frame) = self
                .decoder
                .try_next_packet(CompressionThreshold::default())?
            {
                return Ok(frame);
            }
            let mut buffer = [0; 1024];
            let read = self.stream.read(&mut buffer)?;
            assert_ne!(read, 0, "the client closed the connection");
            let bytes = buffer
                .get(..read)
                .context("a read never exceeds the buffer")?;
            self.decoder.queue_bytes(BytesMut::from(bytes));
        }
    }

    pub fn next_packet<P: Packet + for<'a> Decode<'a>>(&mut self) -> anyhow::Result<P> {
        loop {
            let frame = self.next_frame()?;
            if frame.id == P::ID {
                return Ok(P::decode(&mut &frame.body[..])?);
            }
        }
    }

    pub fn each_before<P: Packet + for<'a> Decode<'a>, Marker: Packet>(
        &mut self,
    ) -> anyhow::Result<Vec<P>> {
        self.bodies_before::<P, Marker>()?
            .iter()
            .map(|body| Ok(P::decode(&mut &body[..])?))
            .collect()
    }

    pub fn bodies_before<P: Packet, Marker: Packet>(&mut self) -> anyhow::Result<Vec<Vec<u8>>> {
        let mut bodies = Vec::new();
        loop {
            let frame = self.next_frame()?;
            if frame.id == Marker::ID {
                return Ok(bodies);
            }
            if frame.id == P::ID {
                bodies.push(frame.body.to_vec());
            }
        }
    }

    pub fn assert_next_information(
        &mut self,
        configured: ClientInformation,
        view_distance: u8,
    ) -> anyhow::Result<()> {
        let frame = self.next_frame()?;
        assert_eq!(
            frame.id,
            ServerboundClientInformation::ID,
            "the play client information"
        );
        assert_eq!(
            ClientInformation::decode(&mut &frame.body[..])?,
            ClientInformation {
                view_distance,
                ..configured
            },
            "only the view distance differs from the configuration"
        );
        Ok(())
    }
}
