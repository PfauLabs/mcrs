use std::collections::BTreeSet;
use std::time::Instant;

use anyhow::Context;
use mcrs_minecraft_network::{FrameBuffers, RawConnection, ReceivedPacket};
use mcrs_minecraft_protocol::common::{KeepAlive, Pong};
use mcrs_minecraft_protocol::game::{ClientboundKeepAlive, ServerboundKeepAlive};
use mcrs_minecraft_protocol::{Bounded, Decode, Encode, Packet, VarInt};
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

use crate::speech::Speech;
use crate::walk::Walk;
use mcrs_minecraft_lobby_scenario::Crowd;
use mcrs_process_usage::unix_now;

const COLUMNS_PER_TICK: f32 = 64.0;
const OFFLINE_UUID_VERSION: u8 = 3;

pub(crate) struct Client {
    connection: RawConnection<Speech>,
    buffers: FrameBuffers<Speech>,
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
    pub fn new(connection: RawConnection<Speech>, walk: Walk) -> Self {
        Self {
            connection,
            buffers: FrameBuffers::default(),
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

    pub(crate) fn receive(&mut self) -> anyhow::Result<Option<ReceivedPacket>> {
        self.connection
            .try_recv()
            .context("the server ended the connection")
    }

    pub(crate) fn say<P: Packet + Encode>(&mut self, packet: &P) -> anyhow::Result<()> {
        self.connection
            .append(packet, &mut self.buffers)
            .with_context(|| format!("the bot cannot write {}", P::NAME))
    }

    pub fn answer(&mut self, packet: &ReceivedPacket) -> anyhow::Result<Heard> {
        let at = packet.timestamp;
        let body = &mut &packet.payload[..];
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
        self.say(&ServerboundClientTickEnd)?;
        self.connection.flush().context("the bot cannot send")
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
