use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use anyhow::Context;
use bytes::BytesMut;
use mcrs_minecraft_protocol::common::{KeepAlive, Pong};
use mcrs_minecraft_protocol::game::{ClientboundKeepAlive, ServerboundKeepAlive};
use mcrs_minecraft_protocol::{
    CompressionThreshold, Packet, PacketEncoder, RECORD_LENGTH_BYTES, write_record,
};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundAddEntity, ClientboundChunkBatchFinished, ClientboundChunkCacheRadius,
    ClientboundCommandSuggestions, ClientboundForgetLevelChunk, ClientboundLevelChunkWithLight,
    ClientboundLogin, ClientboundPing, ClientboundPlayerPosition, ClientboundRemoveEntities,
};
use mcrs_minecraft_protocol_field::player::MessageSignature;
use mcrs_minecraft_protocol_serverbound::MoveFlags;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundAcceptTeleportation, ServerboundChat, ServerboundChunkBatchReceived,
    ServerboundClientTickEnd, ServerboundMovePlayerPos, ServerboundMovePlayerPosRot,
    ServerboundMovePlayerRot, ServerboundPlayerLoaded, ServerboundPong, ServerboundPunch,
};
use mcrs_minecraft_wire::{Bounded, Decode, Encode, VarInt};

use crate::inbox::{Arrived, Wanted};
use crate::link::{CountedWrite, ShapedRead};
use crate::speech::Speech;
use crate::walk::Walk;
use mcrs_minecraft_lobby_scenario::Crowd;
use mcrs_process_usage::unix_now;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const COLUMNS_PER_TICK: f32 = 64.0;
const OFFLINE_UUID_VERSION: u8 = 3;
const CHUNK_POSITION_BYTES: usize = 2 * size_of::<i32>();
const UUID_VERSION_END: usize = VarInt::MAX_SIZE + 7;
const CLOSE_LIMIT: Duration = Duration::from_secs(30);

fn payload_read(id: i32) -> usize {
    match id {
        ClientboundPlayerPosition::ID
        | ClientboundKeepAlive::ID
        | ClientboundPing::ID
        | ClientboundForgetLevelChunk::ID
        | ClientboundChunkCacheRadius::ID
        | ClientboundRemoveEntities::ID => usize::MAX,
        ClientboundLevelChunkWithLight::ID => CHUNK_POSITION_BYTES,
        ClientboundCommandSuggestions::ID => VarInt::MAX_SIZE,
        ClientboundAddEntity::ID => UUID_VERSION_END,
        _ => 0,
    }
}

async fn drain(mut reader: ShapedRead) {
    let mut scratch = [0; 4096];
    let read_out =
        async { while matches!(reader.read(&mut scratch).await, Ok(read) if read > 0) {} };
    if tokio::time::timeout(CLOSE_LIMIT, read_out).await.is_err() {
        eprintln!("a server kept a connection open after a bot left it");
    }
}

pub(crate) struct Client {
    writer: CountedWrite,
    speech: Speech,
    threshold: CompressionThreshold,
    encoder: PacketEncoder,
    record: BytesMut,
    translated: BytesMut,
    walk: Walk,
    is_placed: bool,
    pub players: BTreeSet<i32>,
    pub columns: BTreeSet<(i32, i32)>,
    pub view_radius: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Heard {
    Login { at: Instant },
    Placed { at: Instant },
    Columns { at: Instant },
    Suggestions { at: Instant, id: i32 },
    Nothing,
}

impl Client {
    pub fn new(
        writer: CountedWrite,
        speech: Speech,
        threshold: CompressionThreshold,
        walk: Walk,
    ) -> Self {
        Self {
            writer,
            speech,
            threshold,
            encoder: PacketEncoder::new(),
            record: BytesMut::new(),
            translated: BytesMut::new(),
            walk,
            is_placed: false,
            players: BTreeSet::new(),
            columns: BTreeSet::new(),
            view_radius: 0,
        }
    }

    pub(crate) fn is_placed(&self) -> bool {
        self.is_placed
    }

    pub(crate) fn wanted(&self, wire_id: i32) -> Wanted {
        let id = self.speech.game_id(wire_id);
        Wanted {
            id,
            payload: payload_read(id),
        }
    }

    pub(crate) fn say<P: Packet + Encode>(&mut self, packet: &P) -> anyhow::Result<()> {
        self.append(packet)
            .with_context(|| format!("the bot cannot write {}", P::NAME))
    }

    fn append<P: Packet + Encode>(&mut self, packet: &P) -> anyhow::Result<()> {
        self.record.clear();
        write_record(&mut self.record, packet)?;
        let native = self.record.get(RECORD_LENGTH_BYTES..).unwrap_or_default();
        let spoken = if self.speech.is_native() {
            native
        } else {
            self.translated.clear();
            self.speech
                .translate(native, &mut self.translated)
                .context("the protocol of the bot has no such packet")?;
            &self.translated[..]
        };
        self.encoder.append_encoded(spoken, self.threshold)?;
        Ok(())
    }

    pub(crate) async fn flush(&mut self) -> anyhow::Result<()> {
        self.writer
            .write_all(self.encoder.framed())
            .await
            .context("the bot cannot send")?;
        self.encoder.clear();
        Ok(())
    }

    pub(crate) async fn leave(mut self, reader: ShapedRead) {
        if self.writer.shutdown().await.is_ok() {
            tokio::spawn(drain(reader));
        }
    }

    pub fn answer(&mut self, packet: &Arrived<'_>, at: Instant) -> anyhow::Result<Heard> {
        let body = &mut &packet.head[..];
        if packet.id == ClientboundPlayerPosition::ID {
            let teleport = ClientboundPlayerPosition::decode(body)?;
            self.say(&ServerboundAcceptTeleportation {
                teleport_id: teleport.teleport_id,
                position: teleport.position.into(),
                look: teleport.look,
            })?;
            self.walk.placed(teleport.position, !self.is_placed);
            self.is_placed = true;
            return Ok(Heard::Placed { at });
        } else if packet.id == ClientboundChunkBatchFinished::ID {
            self.say(&ServerboundChunkBatchReceived {
                desired_chunks_per_tick: COLUMNS_PER_TICK,
            })?;
            return Ok(Heard::Columns { at });
        } else if packet.id == ClientboundLevelChunkWithLight::ID {
            let x = i32::decode(body)?;
            let z = i32::decode(body)?;
            self.columns.insert((x, z));
        } else if packet.id == ClientboundForgetLevelChunk::ID {
            let gone = ClientboundForgetLevelChunk::decode(body)?;
            self.columns.remove(&(gone.x, gone.z));
        } else if packet.id == ClientboundChunkCacheRadius::ID {
            self.view_radius = ClientboundChunkCacheRadius::decode(body)?.radius.0;
        } else if packet.id == ClientboundKeepAlive::ID {
            let payload = ClientboundKeepAlive::decode(body)?.0.payload;
            self.say(&ServerboundKeepAlive(KeepAlive { payload }))?;
        } else if packet.id == ClientboundPing::ID {
            let payload = ClientboundPing::decode(body)?.id;
            self.say(&ServerboundPong(Pong { payload }))?;
        } else if packet.id == ClientboundLogin::ID {
            return Ok(Heard::Login { at });
        } else if packet.id == ClientboundCommandSuggestions::ID {
            let VarInt(id) = VarInt::decode(body)?;
            return Ok(Heard::Suggestions { at, id });
        } else if packet.id == ClientboundAddEntity::ID {
            let VarInt(entity) = VarInt::decode(body)?;
            let version = body.get(6).map(|byte| byte >> 4);
            if version == Some(OFFLINE_UUID_VERSION) {
                self.players.insert(entity);
            }
        } else if packet.id == ClientboundRemoveEntities::ID {
            let VarInt(count) = VarInt::decode(body)?;
            for _ in 0..count {
                let VarInt(entity) = VarInt::decode(body)?;
                self.players.remove(&entity);
            }
        }
        Ok(Heard::Nothing)
    }

    pub fn loaded(&mut self) -> anyhow::Result<()> {
        self.say(&ServerboundPlayerLoaded)
    }

    pub(crate) fn end_tick(&mut self, crowd: &Crowd) -> anyhow::Result<()> {
        if self.is_placed {
            self.act(crowd)?;
        }
        self.say(&ServerboundClientTickEnd)
    }

    fn act(&mut self, crowd: &Crowd) -> anyhow::Result<()> {
        let step = self.walk.step(crowd);
        let flags = MoveFlags::new().with_on_ground(!step.in_air);
        match (step.moved_to, step.looked) {
            (Some(position), Some(look)) => self.say(&ServerboundMovePlayerPosRot {
                position: position.into(),
                look,
                flags,
            })?,
            (Some(position), None) => self.say(&ServerboundMovePlayerPos {
                position: position.into(),
                flags,
            })?,
            (None, Some(look)) => self.say(&ServerboundMovePlayerRot { look, flags })?,
            (None, None) => {}
        }
        if step.swings {
            self.say(&ServerboundPunch)?;
        }
        if step.chats {
            self.say(&ServerboundChat {
                message: Bounded("hello from the lobby"),
                timestamp: unix_now() * 1000,
                salt: 0,
                signature: None,
                last_seen_messages: MessageSignature {
                    offset: VarInt(0),
                    acknowledged: [0; 3],
                    checksum: 0,
                },
            })?;
        }
        Ok(())
    }
}
