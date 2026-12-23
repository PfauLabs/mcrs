use std::collections::VecDeque;
use std::io;
use std::io::Read;
use std::io::Write;
use std::mem;
use std::net::TcpStream;
use std::time::Duration;
use std::time::Instant;

use bytes::Bytes;
use bytes::BytesMut;
use flate2::Decompress;
use mcrs_minecraft_client_ticks::Event;
use mcrs_minecraft_protocol::CompressionThreshold;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::PacketEncoder;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::frame::decompress;
use mcrs_minecraft_protocol::frame::split_frame;
use mcrs_minecraft_protocol::handshake::Intent;
use mcrs_minecraft_protocol::handshake::ServerboundHandshake;
use mcrs_minecraft_protocol::login::LoginCompression;
use mcrs_minecraft_protocol::table::configuration_clientbound;
use mcrs_minecraft_protocol::table::configuration_serverbound;
use mcrs_minecraft_protocol::table::game_clientbound;
use mcrs_minecraft_protocol::table::game_serverbound;
use mcrs_minecraft_protocol::table::login_clientbound;
use mcrs_minecraft_protocol::table::login_serverbound;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPing;

use crate::cheat::Cheat;
use crate::cheat::Module;
use crate::delay::Delay;
use crate::names::Names;
use crate::play::Play;
use crate::play::decode_clientbound;
use crate::play::decode_serverbound;
use crate::play::name_of;

const POLL: Duration = Duration::from_millis(1);

pub(crate) enum Observed {
    Applied(u64, Event),
    Sent(u64, Event),
    Loaded,
    Rewritten,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) enum State {
    Handshake,
    Status,
    Login,
    Configuration,
    Play,
}

pub(crate) struct Inbound {
    pub(crate) stream: TcpStream,
    pub(crate) buffer: BytesMut,
    pub(crate) outgoing: Vec<u8>,
    pub(crate) threshold: CompressionThreshold,
    pub(crate) inflater: Option<Decompress>,
    state: State,
}

impl Inbound {
    pub(crate) fn new(stream: TcpStream) -> Self {
        Self {
            stream,
            buffer: BytesMut::new(),
            outgoing: Vec::new(),
            threshold: CompressionThreshold::default(),
            inflater: None,
            state: State::Handshake,
        }
    }
}

struct Probe {
    id: i32,
    events: Vec<(u64, Event)>,
}

pub(crate) struct Connection {
    client: Inbound,
    server: Inbound,
    stored: CompressionThreshold,
    encoder: PacketEncoder,
    in_bundle: bool,
    unprobed: Vec<(u64, Event)>,
    probes: VecDeque<Probe>,
    next_probe: i32,
    player: Option<i32>,
    start: Instant,
    from_client: Delay<Bytes>,
    to_client: Delay<Vec<u8>>,
    cheat: Option<Cheat>,
    last_move: Option<(Bytes, Vec<Event>)>,
}

impl Connection {
    pub(crate) fn new(
        client: TcpStream,
        server: TcpStream,
        trace: &[Duration],
        cheat: Option<Module>,
    ) -> anyhow::Result<Self> {
        for stream in [&client, &server] {
            stream.set_read_timeout(Some(POLL))?;
            stream.set_nodelay(true)?;
        }
        Ok(Self {
            client: Inbound::new(client),
            server: Inbound::new(server),
            stored: CompressionThreshold::default(),
            encoder: PacketEncoder::new(),
            in_bundle: false,
            unprobed: Vec::new(),
            probes: VecDeque::new(),
            next_probe: i32::MIN,
            player: None,
            start: Instant::now(),
            from_client: Delay::new(trace.to_vec()),
            to_client: Delay::new(trace.to_vec()),
            cheat: cheat.map(Cheat::new),
            last_move: None,
        })
    }

    pub(crate) fn poll(&mut self, names: &Names, out: &mut Vec<Observed>) -> anyhow::Result<bool> {
        if !receive(&mut self.client)? {
            return Ok(false);
        }
        let now = Instant::now();
        while let Some(frame) = next_frame(&mut self.client)? {
            self.from_client.push(now, frame);
        }
        while let Some(frame) = self.from_client.pop_due(now) {
            self.client_frame(frame, out)?;
        }
        flush(&mut self.server)?;
        if !receive(&mut self.server)? {
            return Ok(false);
        }
        let now = Instant::now();
        while let Some(frame) = next_frame(&mut self.server)? {
            self.server_frame(names, frame)?;
        }
        if !self.client.outgoing.is_empty() {
            self.to_client
                .push(now, mem::take(&mut self.client.outgoing));
        }
        while let Some(bytes) = self.to_client.pop_due(now) {
            self.client.stream.write_all(&bytes)?;
        }
        Ok(true)
    }

    fn time(&self) -> u64 {
        u64::try_from(self.start.elapsed().as_micros()).unwrap_or(u64::MAX)
    }

    fn client_frame(&mut self, frame: Bytes, out: &mut Vec<Observed>) -> anyhow::Result<()> {
        let packet = decompress(
            frame.clone(),
            self.client.threshold,
            &mut self.client.inflater,
        )?;
        let mut body = &packet[..];
        let id = VarInt::decode(&mut body)?.0;
        match self.client.state {
            State::Handshake => {
                let state = match ServerboundHandshake::decode(&mut body)?.intent {
                    Intent::Status => State::Status,
                    Intent::Login | Intent::Transfer => State::Login,
                };
                self.client.state = state;
                self.server.state = state;
            }
            State::Login if name_of(login_serverbound::NAMES, id) == "login_acknowledged" => {
                self.client.state = State::Configuration;
                send_frame(&mut self.server.outgoing, &frame)?;
                self.client.threshold = self.stored;
                return Ok(());
            }
            State::Configuration
                if name_of(configuration_serverbound::NAMES, id) == "finish_configuration" =>
            {
                self.client.state = State::Play;
            }
            State::Play if name_of(game_serverbound::NAMES, id) == "configuration_acknowledged" => {
                self.client.state = State::Configuration;
            }
            State::Play => {
                if self.cheat.is_some()
                    && let Play::Ping(probe) = decode_serverbound(id, body)?
                    && self.probes.front().is_some_and(|front| front.id == probe)
                {
                    return self.play_frame(id, body, frame, out);
                }
                let mut rewritten = None;
                if let Some(cheat) = &mut self.cheat {
                    let name = name_of(game_serverbound::NAMES, id);
                    if name == "accept_teleportation" {
                        cheat.teleported();
                    }
                    rewritten = cheat.rewrite(id, name, body, self.player)?;
                }
                let Some(packets) = rewritten else {
                    return self.play_frame(id, body, frame, out);
                };
                out.push(Observed::Rewritten);
                if packets.is_empty()
                    && let Play::Events(events) = decode_serverbound(id, body)?
                {
                    let time = self.time();
                    out.extend(
                        events
                            .into_iter()
                            .map(|event| Observed::Sent(time, Event::Removed(Box::new(event)))),
                    );
                }
                for packet in packets {
                    let mut body = &packet[..];
                    let id = VarInt::decode(&mut body)?.0;
                    let frame = reframe(&packet, self.client.threshold, &mut self.encoder)?;
                    self.play_frame(id, body, frame, out)?;
                }
                return Ok(());
            }
            State::Status | State::Login | State::Configuration => {}
        }
        send_frame(&mut self.server.outgoing, &frame)
    }

    fn play_frame(
        &mut self,
        id: i32,
        body: &[u8],
        frame: Bytes,
        out: &mut Vec<Observed>,
    ) -> anyhow::Result<()> {
        match decode_serverbound(id, body)? {
            Play::Ping(probe) if self.probes.front().is_some_and(|front| front.id == probe) => {
                if let Some(answered) = self.probes.pop_front() {
                    out.extend(
                        answered
                            .events
                            .into_iter()
                            .map(|(time, event)| Observed::Applied(time, event)),
                    );
                }
                return Ok(());
            }
            Play::Loaded => out.push(Observed::Loaded),
            Play::Events(events) => {
                let time = self.time();
                let tick_end = events.contains(&Event::TickEnd);
                if self.cheat.is_some()
                    && events.iter().any(|event| matches!(event, Event::Move(_)))
                {
                    self.last_move = Some((frame.clone(), events.clone()));
                }
                out.extend(events.into_iter().map(|event| Observed::Sent(time, event)));
                if tick_end && self.cheat.as_mut().is_some_and(Cheat::repeats_tick) {
                    send_frame(&mut self.server.outgoing, &frame)?;
                    if let Some((moved, events)) = &self.last_move {
                        send_frame(&mut self.server.outgoing, moved)?;
                        out.extend(
                            events
                                .iter()
                                .map(|event| Observed::Sent(time, event.clone())),
                        );
                    }
                    out.extend([Observed::Rewritten, Observed::Sent(time, Event::TickEnd)]);
                }
            }
            Play::Login(_) | Play::Ping(_) | Play::Bundle => {}
        }
        send_frame(&mut self.server.outgoing, &frame)
    }

    fn server_frame(&mut self, names: &Names, frame: Bytes) -> anyhow::Result<()> {
        let packet = decompress(
            frame.clone(),
            self.server.threshold,
            &mut self.server.inflater,
        )?;
        let mut body = &packet[..];
        let id = VarInt::decode(&mut body)?.0;
        let mut finished = false;
        match self.server.state {
            State::Login => match name_of(login_clientbound::NAMES, id) {
                "setup_compression" => {
                    self.stored =
                        CompressionThreshold(LoginCompression::decode(&mut body)?.threshold.0);
                }
                "login_finished" => {
                    self.server.state = State::Configuration;
                    finished = true;
                }
                _ => {}
            },
            State::Configuration
                if name_of(configuration_clientbound::NAMES, id) == "finish_configuration" =>
            {
                self.server.state = State::Play;
            }
            State::Play if name_of(game_clientbound::NAMES, id) == "start_configuration" => {
                self.server.state = State::Configuration;
            }
            State::Play => match decode_clientbound(names, self.player, id, body)? {
                Play::Login(player) => self.player = Some(player),
                Play::Bundle => self.in_bundle = !self.in_bundle,
                Play::Events(events) => {
                    let time = self.time();
                    self.unprobed
                        .extend(events.into_iter().map(|event| (time, event)));
                }
                Play::Loaded | Play::Ping(_) => {}
            },
            State::Handshake | State::Status | State::Configuration => {}
        }
        send_frame(&mut self.client.outgoing, &frame)?;
        if finished {
            self.server.threshold = self.stored;
        }
        if !self.unprobed.is_empty() && !self.in_bundle {
            self.probe()?;
        }
        Ok(())
    }

    fn probe(&mut self) -> anyhow::Result<()> {
        let id = self.next_probe;
        self.next_probe = self.next_probe.wrapping_add(1);
        self.encoder
            .append_packet(&ClientboundPing { id }, self.server.threshold)?;
        self.client
            .outgoing
            .extend_from_slice(self.encoder.framed());
        self.encoder.clear();
        self.probes.push_back(Probe {
            id,
            events: mem::take(&mut self.unprobed),
        });
        Ok(())
    }
}

pub(crate) fn receive(inbound: &mut Inbound) -> anyhow::Result<bool> {
    let mut chunk = [0; 64 * 1024];
    loop {
        match inbound.stream.read(&mut chunk) {
            Ok(0) => return Ok(false),
            Ok(read) => {
                inbound
                    .buffer
                    .extend_from_slice(chunk.get(..read).unwrap_or_default());
                if read < chunk.len() {
                    return Ok(true);
                }
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                return Ok(true);
            }
            Err(error) => return Err(error.into()),
        }
    }
}

pub(crate) fn flush(inbound: &mut Inbound) -> anyhow::Result<()> {
    inbound.stream.write_all(&inbound.outgoing)?;
    inbound.outgoing.clear();
    Ok(())
}

pub(crate) fn next_frame(inbound: &mut Inbound) -> anyhow::Result<Option<Bytes>> {
    match split_frame(&mut inbound.buffer) {
        Ok(frame) => Ok(Some(frame)),
        Err(error) if error.is_incomplete() => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn reframe(
    packet: &[u8],
    threshold: CompressionThreshold,
    encoder: &mut PacketEncoder,
) -> anyhow::Result<Bytes> {
    encoder.append_encoded(packet, threshold)?;
    let mut framed = BytesMut::from(encoder.framed());
    encoder.clear();
    Ok(split_frame(&mut framed)?)
}

pub(crate) fn send_frame(outgoing: &mut Vec<u8>, frame: &[u8]) -> anyhow::Result<()> {
    VarInt(i32::try_from(frame.len())?).encode(&mut *outgoing)?;
    outgoing.extend_from_slice(frame);
    Ok(())
}
