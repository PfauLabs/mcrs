use crate::disconnect_cause::DisconnectCause;
use crate::player_chat::UnsignedPlayerChat;
use alloc::boxed::Box;
use alloc::vec::Vec;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, MessageWriter};
use bytes::{BufMut, Bytes, BytesMut};
use core::ops::Range;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_protocol::frame::PacketLife;
use mcrs_minecraft_protocol::{Encode, Packet};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundBlockChangedAck, ClientboundBlockDestruction, ClientboundBlockEntityData,
    ClientboundBlockEvent, ClientboundBlockUpdate, ClientboundChangeDifficulty,
    ClientboundChunkBatchFinished, ClientboundChunkBatchStart, ClientboundChunkCacheRadius,
    ClientboundCommandSuggestions, ClientboundContainerClose, ClientboundContainerSetContent,
    ClientboundContainerSetSlot, ClientboundDisguisedChat, ClientboundEntityEvent,
    ClientboundEntityPositionSync, ClientboundForgetLevelChunk, ClientboundGameEvent,
    ClientboundHurtAnimation, ClientboundLevelEvent, ClientboundLightUpdate, ClientboundLogin,
    ClientboundOpenScreen, ClientboundPing, ClientboundPlayerAbilities,
    ClientboundPlayerCombatKill, ClientboundPlayerLookAt, ClientboundPlayerPosition,
    ClientboundRespawn, ClientboundSectionBlocksUpdate, ClientboundSetChunkCacheCenter,
    ClientboundSetCursorItem, ClientboundSetHealth, ClientboundSetHeldSlot, ClientboundSetTime,
    ClientboundSystemChatPacket, ClientboundTabList, ClientboundTickingState,
    ClientboundTickingStep,
};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_text::Text;
use mcrs_voxel::ColumnPos;
use smallvec::SmallVec;

#[derive(Message, Clone, Debug)]
pub struct OutboundPlayerPacket {
    pub target: PacketTarget,
    pub data: PacketPayload,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BatchNumber(pub u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrowdPicks {
    pub batch: BatchNumber,
    pub picks: Range<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneryPlace {
    Column(ColumnPos),
    AfterView,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneryGrant {
    pub place: SceneryPlace,
    pub bytes: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PacketTarget {
    SinglePlayer(PlayerSession),
    AllInDim(Entity),
    AllPlayers,
    PlayerSet(SmallVec<[PlayerSession; 2]>),
}

pub fn to(session: PlayerSession, data: PacketPayload) -> OutboundPlayerPacket {
    to_target(PacketTarget::SinglePlayer(session), data)
}

pub fn disconnect(
    session: PlayerSession,
    cause: DisconnectCause,
    reason: Text,
) -> OutboundPlayerPacket {
    to(session, PacketPayload::Disconnect { cause, reason })
}

pub fn illegal_characters(session: PlayerSession) -> OutboundPlayerPacket {
    disconnect(
        session,
        DisconnectCause::IllegalChat,
        Text::translate("multiplayer.disconnect.illegal_characters", Vec::new()),
    )
}

pub fn unexpected_last_seen(session: PlayerSession) -> OutboundPlayerPacket {
    disconnect(
        session,
        DisconnectCause::ChatValidation,
        Text::translate("multiplayer.disconnect.chat_validation_failed", Vec::new()),
    )
}

pub fn send_own_entity_state(
    writer: &mut MessageWriter<OutboundPlayerPacket>,
    session: PlayerSession,
    packet: &(impl Packet + Encode),
    subject: &str,
) {
    let mut bytes = BytesMut::new().writer();
    match packet.encode_with_id(&mut bytes) {
        Ok(()) => {
            let packet = bytes.into_inner().freeze();
            writer.write(to(session, PacketPayload::OwnEntityState(packet)));
        }
        Err(error) => {
            tracing::warn!(
                ?session,
                "the {subject} of a player did not encode: {error}"
            );
        }
    }
}

pub fn scenery(
    target: PacketTarget,
    column: ColumnPos,
    packet: &(impl Packet + Encode),
) -> mcrs_minecraft_protocol::Result<OutboundPlayerPacket> {
    let mut bytes = BytesMut::new().writer();
    packet.encode_with_id(&mut bytes)?;
    let packet = bytes.into_inner().freeze();
    Ok(to_target(target, PacketPayload::Scenery { column, packet }))
}

pub fn to_target(target: PacketTarget, data: PacketPayload) -> OutboundPlayerPacket {
    OutboundPlayerPacket { target, data }
}

#[derive(Clone, Debug)]
pub enum PacketPayload {
    LightUpdate(Box<ClientboundLightUpdate<'static>>),
    BlockUpdate(ClientboundBlockUpdate),
    SectionBlocksUpdate(ClientboundSectionBlocksUpdate<'static>),
    BlockEntityData(ClientboundBlockEntityData),
    BlockEvent(ClientboundBlockEvent),
    LevelEvent(ClientboundLevelEvent),
    BlockChangedAck(ClientboundBlockChangedAck),
    BlockDestruction(ClientboundBlockDestruction),
    Disconnect {
        cause: DisconnectCause,
        reason: Text,
    },
    ChunkLoad {
        column: ColumnPos,
        packet: Bytes,
        life: PacketLife,
    },
    ChunkUnload(ClientboundForgetLevelChunk),
    ChunkBatchStart(ClientboundChunkBatchStart),
    ChunkBatchFinished(ClientboundChunkBatchFinished),
    Replication(Vec<Bytes>),
    Crowd(CrowdPicks),
    EntityPosSync(ClientboundEntityPositionSync),
    PlayerLogin(Box<ClientboundLogin>),
    Respawn(Box<ClientboundRespawn>),
    OpLevelEntityEvent(ClientboundEntityEvent),
    SetChunkCacheCenter(ClientboundSetChunkCacheCenter),
    SetChunkCacheRadius(ClientboundChunkCacheRadius),
    PlayerInfo(Bytes),
    TabList(ClientboundTabList<'static>),
    PlayerPosition(ClientboundPlayerPosition),
    PlayerLookAt(ClientboundPlayerLookAt),
    PlayerAbilities(ClientboundPlayerAbilities),
    OwnEntityState(Bytes),
    Scenery {
        column: ColumnPos,
        packet: Bytes,
    },
    SceneryGrant(SceneryGrant),
    Ping(ClientboundPing),
    SystemChat(ClientboundSystemChatPacket<'static>),
    PlayerChat(Box<UnsignedPlayerChat>),
    DisguisedChat(ClientboundDisguisedChat<'static>),
    GameEvent(ClientboundGameEvent),
    Commands {
        packet: Bytes,
        life: PacketLife,
    },
    CommandSuggestions(ClientboundCommandSuggestions<'static>),
    SetTime(ClientboundSetTime),
    ChangeDifficulty(ClientboundChangeDifficulty),
    TickingState(ClientboundTickingState),
    TickingStep(ClientboundTickingStep),
    SetHealth(ClientboundSetHealth),
    HurtAnimation(ClientboundHurtAnimation),
    PlayerCombatKill(ClientboundPlayerCombatKill<'static>),
    SetHeldSlot(ClientboundSetHeldSlot),
    ContainerSetContent(ClientboundContainerSetContent),
    ContainerSetSlot(ClientboundContainerSetSlot),
    SetCursorItem(ClientboundSetCursorItem),
    OpenScreen(ClientboundOpenScreen<'static>),
    ContainerClose(ClientboundContainerClose),
    CustomPayload {
        channel: ResourceLocationBuf,
        data: Bytes,
    },
}
