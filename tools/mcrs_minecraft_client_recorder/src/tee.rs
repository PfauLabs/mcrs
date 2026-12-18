use std::fs::File;
use std::io;
use std::io::BufWriter;
use std::io::Read;
use std::io::Write;
use std::net::TcpListener;
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;
use std::time::Instant;

use anyhow::Context;
use anyhow::bail;
use bytes::Bytes;
use mcrs_minecraft_protocol::CompressionThreshold;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::frame::MAX_UNCOMPRESSED_PACKET;
use mcrs_minecraft_protocol::frame::decompress;
use mcrs_minecraft_protocol::handshake::Intent;
use mcrs_minecraft_protocol::handshake::ServerboundHandshake;

use crate::proxy::Inbound;
use crate::proxy::State;
use crate::proxy::flush;
use crate::proxy::next_frame;
use crate::proxy::receive;
use crate::proxy::send_frame;

pub(crate) const MAGIC: [u8; 8] = *b"MCRSCAP\x01";

const HANDSHAKE_INTENTION: i32 = 0;
const LOGIN_CLIENTBOUND_HELLO: i32 = 1;
const LOGIN_CLIENTBOUND_FINISHED: i32 = 2;
const LOGIN_CLIENTBOUND_COMPRESSION: i32 = 3;
const LOGIN_SERVERBOUND_ACKNOWLEDGED: i32 = 3;
const CONFIGURATION_SERVERBOUND_FINISH: i32 = 3;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) enum Direction {
    Serverbound,
    Clientbound,
}

impl Direction {
    fn code(self) -> u8 {
        match self {
            Self::Serverbound => 0,
            Self::Clientbound => 1,
        }
    }

    fn from_code(code: u8) -> anyhow::Result<Self> {
        match code {
            0 => Ok(Self::Serverbound),
            1 => Ok(Self::Clientbound),
            _ => bail!("unknown direction code {code}"),
        }
    }
}

fn state_code(state: State) -> u8 {
    match state {
        State::Handshake => 0,
        State::Status => 1,
        State::Login => 2,
        State::Configuration => 3,
        State::Play => 4,
    }
}

fn state_from_code(code: u8) -> anyhow::Result<State> {
    match code {
        0 => Ok(State::Handshake),
        1 => Ok(State::Status),
        2 => Ok(State::Login),
        3 => Ok(State::Configuration),
        4 => Ok(State::Play),
        _ => bail!("unknown state code {code}"),
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Record {
    pub(crate) micros: u64,
    pub(crate) direction: Direction,
    pub(crate) state: State,
    pub(crate) protocol: u32,
    pub(crate) packet: Vec<u8>,
}

impl Record {
    pub(crate) fn write(&self, out: &mut impl Write) -> anyhow::Result<()> {
        out.write_all(&self.micros.to_be_bytes())?;
        out.write_all(&[self.direction.code(), state_code(self.state)])?;
        out.write_all(&self.protocol.to_be_bytes())?;
        out.write_all(&u32::try_from(self.packet.len())?.to_be_bytes())?;
        out.write_all(&self.packet)?;
        Ok(())
    }

    fn read(input: &mut impl Read) -> anyhow::Result<Option<Self>> {
        let mut head = [0; 18];
        let mut filled = 0;
        while filled < head.len() {
            let read = input.read(head.get_mut(filled..).unwrap_or_default())?;
            if read == 0 && filled == 0 {
                return Ok(None);
            }
            if read == 0 {
                bail!("the capture ends inside a record header");
            }
            filled += read;
        }
        let [
            m0,
            m1,
            m2,
            m3,
            m4,
            m5,
            m6,
            m7,
            direction,
            state,
            p0,
            p1,
            p2,
            p3,
            l0,
            l1,
            l2,
            l3,
        ] = head;
        let length = usize::try_from(u32::from_be_bytes([l0, l1, l2, l3]))?;
        if length > MAX_UNCOMPRESSED_PACKET {
            bail!("a packet of {length} bytes is longer than {MAX_UNCOMPRESSED_PACKET}");
        }
        let mut packet = vec![0; length];
        input
            .read_exact(&mut packet)
            .context("the capture ends inside a packet")?;
        Ok(Some(Self {
            micros: u64::from_be_bytes([m0, m1, m2, m3, m4, m5, m6, m7]),
            direction: Direction::from_code(direction)?,
            state: state_from_code(state)?,
            protocol: u32::from_be_bytes([p0, p1, p2, p3]),
            packet,
        }))
    }
}

pub(crate) fn read_capture(input: &mut impl Read) -> anyhow::Result<Vec<Record>> {
    let mut magic = [0; 8];
    input
        .read_exact(&mut magic)
        .context("the capture has no magic")?;
    if magic != MAGIC {
        bail!("the file is not a capture of this format");
    }
    let mut records = Vec::new();
    while let Some(record) = Record::read(input)? {
        records.push(record);
    }
    Ok(records)
}

pub(crate) struct Tee<W: Write> {
    client: Inbound,
    server: Inbound,
    state: State,
    protocol: u32,
    pending: Option<CompressionThreshold>,
    delayed: bool,
    start: Instant,
    out: W,
}

impl<W: Write> Tee<W> {
    pub(crate) fn new(client: TcpStream, server: TcpStream, mut out: W) -> anyhow::Result<Self> {
        for stream in [&client, &server] {
            stream.set_read_timeout(Some(Duration::from_millis(1)))?;
            stream.set_nodelay(true)?;
        }
        out.write_all(&MAGIC)?;
        out.flush()?;
        Ok(Self {
            client: Inbound::new(client),
            server: Inbound::new(server),
            state: State::Handshake,
            protocol: 0,
            pending: None,
            delayed: false,
            start: Instant::now(),
            out,
        })
    }

    #[cfg(test)]
    pub(crate) fn into_output(self) -> W {
        self.out
    }

    pub(crate) fn poll(&mut self) -> anyhow::Result<bool> {
        let client_open = open(receive(&mut self.client))?;
        while let Some(frame) = next_frame(&mut self.client)? {
            self.frame(Direction::Serverbound, frame)?;
        }
        open(flush(&mut self.server).map(|()| true))?;
        let server_open = open(receive(&mut self.server))?;
        while let Some(frame) = next_frame(&mut self.server)? {
            self.frame(Direction::Clientbound, frame)?;
        }
        open(flush(&mut self.client).map(|()| true))?;
        Ok(client_open && server_open)
    }

    fn frame(&mut self, direction: Direction, frame: Bytes) -> anyhow::Result<()> {
        let source = match direction {
            Direction::Serverbound => &mut self.client,
            Direction::Clientbound => &mut self.server,
        };
        let packet = match decompress(frame.clone(), source.threshold, &mut source.inflater) {
            Ok(packet) => packet,
            Err(_) if direction == Direction::Clientbound && self.pending.is_some() => {
                self.delayed = true;
                self.client.threshold = CompressionThreshold::default();
                self.server.threshold = CompressionThreshold::default();
                decompress(
                    frame.clone(),
                    CompressionThreshold::default(),
                    &mut self.server.inflater,
                )?
            }
            Err(error) => return Err(error.into()),
        };
        if direction == Direction::Clientbound && self.state == State::Login && !self.delayed {
            self.pending = None;
        }
        let mut body = &packet[..];
        let id = VarInt::decode(&mut body)?.0;
        let state = self.state;
        let mut server_threshold = None;
        let mut client_threshold = None;
        match (state, direction) {
            (State::Handshake, Direction::Serverbound) if id == HANDSHAKE_INTENTION => {
                let handshake = ServerboundHandshake::decode(&mut body)?;
                self.protocol = u32::try_from(handshake.protocol_version.0)?;
                self.state = match handshake.intent {
                    Intent::Status => State::Status,
                    Intent::Login | Intent::Transfer => State::Login,
                };
            }
            (State::Login, Direction::Clientbound) if id == LOGIN_CLIENTBOUND_HELLO => {
                bail!("the server asks for encryption; run it with online-mode=false");
            }
            (State::Login, Direction::Clientbound) if id == LOGIN_CLIENTBOUND_COMPRESSION => {
                let threshold = CompressionThreshold(VarInt::decode(&mut body)?.0);
                self.pending = Some(threshold);
                self.client.threshold = threshold;
                self.server.threshold = threshold;
            }
            (State::Login, Direction::Clientbound) if id == LOGIN_CLIENTBOUND_FINISHED => {
                server_threshold = self.pending.filter(|_| self.delayed);
            }
            (State::Login, Direction::Serverbound) if id == LOGIN_SERVERBOUND_ACKNOWLEDGED => {
                self.state = State::Configuration;
                client_threshold = self.pending.filter(|_| self.delayed);
            }
            (State::Configuration, Direction::Serverbound)
                if id == CONFIGURATION_SERVERBOUND_FINISH =>
            {
                self.state = State::Play;
            }
            _ => {}
        }
        Record {
            micros: u64::try_from(self.start.elapsed().as_micros()).unwrap_or(u64::MAX),
            direction,
            state,
            protocol: self.protocol,
            packet: packet.to_vec(),
        }
        .write(&mut self.out)?;
        self.out.flush()?;
        let target = match direction {
            Direction::Serverbound => &mut self.server,
            Direction::Clientbound => &mut self.client,
        };
        send_frame(&mut target.outgoing, &frame)?;
        if let Some(threshold) = client_threshold {
            self.client.threshold = threshold;
        }
        if let Some(threshold) = server_threshold {
            self.server.threshold = threshold;
        }
        Ok(())
    }
}

fn open(result: anyhow::Result<bool>) -> anyhow::Result<bool> {
    match result {
        Err(error)
            if error.downcast_ref::<io::Error>().is_some_and(|error| {
                matches!(
                    error.kind(),
                    io::ErrorKind::ConnectionReset
                        | io::ErrorKind::ConnectionAborted
                        | io::ErrorKind::BrokenPipe
                )
            }) =>
        {
            Ok(false)
        }
        other => other,
    }
}

pub(crate) fn run(arguments: &[String]) -> anyhow::Result<()> {
    let usage = "usage: mcrs_minecraft_client_recorder tee LISTEN_ADDRESS SERVER_ADDRESS OUT_FILE | tee dump FILE";
    if let [dump, file] = arguments
        && dump == "dump"
    {
        return summarize(Path::new(file));
    }
    let [listen, server, out] = arguments else {
        bail!(usage);
    };
    let listener = TcpListener::bind(listen.as_str())
        .with_context(|| format!("could not listen on {listen}"))?;
    println!("connect the client to {listen}; the capture goes to {out}");
    let (client, _) = listener.accept()?;
    client.set_nonblocking(false)?;
    let server = TcpStream::connect(server.as_str())
        .with_context(|| format!("could not connect to {server}"))?;
    let file = BufWriter::new(File::create(Path::new(out))?);
    let mut tee = Tee::new(client, server, file)?;
    while tee.poll()? {}
    println!("the connection closed");
    Ok(())
}

fn summarize(path: &Path) -> anyhow::Result<()> {
    let records = read_capture(&mut io::BufReader::new(File::open(path)?))?;
    let mut counts: Vec<((u8, u8, u32), usize, usize)> = Vec::new();
    for record in &records {
        let key = (
            record.direction.code(),
            state_code(record.state),
            record.protocol,
        );
        match counts.iter_mut().find(|(known, _, _)| *known == key) {
            Some((_, frames, bytes)) => {
                *frames += 1;
                *bytes += record.packet.len();
            }
            None => counts.push((key, 1, record.packet.len())),
        }
    }
    counts.sort_unstable();
    println!("{} frames", records.len());
    for ((direction, state, protocol), frames, bytes) in counts {
        println!(
            "protocol {protocol} direction {} state {state}: {frames} frames, {bytes} bytes",
            if direction == 0 {
                "serverbound"
            } else {
                "clientbound"
            }
        );
    }
    Ok(())
}
