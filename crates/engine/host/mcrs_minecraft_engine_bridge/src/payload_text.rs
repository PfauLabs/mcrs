use bytes::Bytes;
use mcrs_minecraft_engine_bus::{PacketPayload, UnsignedPlayerChat};
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_shape_codec::{list_tag_members, write_text};
use mcrs_minecraft_network::SendError;
use mcrs_minecraft_protocol::common::{
    ClientboundPayload, ClientboundRawPayload, MAX_CLIENTBOUND_PAYLOAD,
};
use mcrs_minecraft_protocol::game::ClientboundDisconnect;
use mcrs_minecraft_protocol::{
    BodyError, Bounded, Encode, EncodedBody, ErrorKind, Packet, PacketError, RawBytes, VarInt,
    WritePacket,
};
use mcrs_minecraft_protocol_clientbound::chat::FilterMask;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundCommandSuggestions, ClientboundCustomPayload, ClientboundDisguisedChat,
    ClientboundOpenScreen, ClientboundPlayerChat, ClientboundPlayerCombatKill,
    ClientboundSystemChatPacket, PlayerChatBody,
};
use mcrs_minecraft_protocol_field::CommandSuggestion;
use mcrs_minecraft_text::{RawText, Text};
use std::borrow::Cow;
use thiserror::Error;
use tracing::warn;

#[derive(Debug, Error)]
pub(crate) enum OutboundError {
    #[error(transparent)]
    Packet(#[from] PacketError),
    #[error(transparent)]
    Send(#[from] SendError),
    #[error("a typed text reached the encoder without its names")]
    TextWithoutNames,
    #[error("a serialized packet reached the encoder")]
    SerializedPacket,
}

impl From<BodyError> for OutboundError {
    fn from(error: BodyError) -> Self {
        Self::Packet(error.into())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Encoding {
    AtOnce,
    AtWrite,
}

pub(crate) struct Texts<'a> {
    pub(crate) names: &'a Option<RegistryNames<'a>>,
    pub(crate) scratch: &'a mut [Vec<u8>; 3],
}

impl Texts<'_> {
    pub(crate) fn list(&mut self, payload: &mut PacketPayload) -> Encoding {
        match payload {
            PacketPayload::SystemChat { .. }
            | PacketPayload::DisguisedChat(_)
            | PacketPayload::PlayerChat(_)
            | PacketPayload::PlayerCombatKill { .. }
            | PacketPayload::Disconnect { .. }
            | PacketPayload::OpenScreen(_)
            | PacketPayload::CommandSuggestions(_) => return Encoding::AtOnce,
            PacketPayload::BlockEntityData(packet) => {
                if let Some((_, data)) = &mut packet.data {
                    list_tag_members(data, self.names);
                }
            }
            PacketPayload::LightUpdate(_)
            | PacketPayload::BlockUpdate(_)
            | PacketPayload::SectionBlocksUpdate(_)
            | PacketPayload::BlockEvent(_)
            | PacketPayload::LevelEvent(_)
            | PacketPayload::BlockChangedAck(_)
            | PacketPayload::BlockDestruction(_)
            | PacketPayload::ChunkLoad { .. }
            | PacketPayload::ChunkUnload(_)
            | PacketPayload::ChunkBatchStart(_)
            | PacketPayload::ChunkBatchFinished(_)
            | PacketPayload::Replication(_)
            | PacketPayload::Crowd(_)
            | PacketPayload::EntityPosSync(_)
            | PacketPayload::PlayerLogin(_)
            | PacketPayload::Respawn(_)
            | PacketPayload::OpLevelEntityEvent(_)
            | PacketPayload::SetChunkCacheCenter(_)
            | PacketPayload::SetChunkCacheRadius(_)
            | PacketPayload::PlayerInfo(_)
            | PacketPayload::TabList(_)
            | PacketPayload::PlayerPosition(_)
            | PacketPayload::PlayerLookAt(_)
            | PacketPayload::PlayerAbilities(_)
            | PacketPayload::OwnEntityState(_)
            | PacketPayload::Scenery { .. }
            | PacketPayload::Ping(_)
            | PacketPayload::GameEvent(_)
            | PacketPayload::Commands { .. }
            | PacketPayload::SetTime(_)
            | PacketPayload::ChangeDifficulty(_)
            | PacketPayload::TickingState(_)
            | PacketPayload::TickingStep(_)
            | PacketPayload::SetHealth(_)
            | PacketPayload::HurtAnimation(_)
            | PacketPayload::SetHeldSlot(_)
            | PacketPayload::ContainerSetContent(_)
            | PacketPayload::ContainerSetSlot(_)
            | PacketPayload::SetCursorItem(_)
            | PacketPayload::ContainerClose(_)
            | PacketPayload::CustomPayload { .. } => {}
        }
        Encoding::AtWrite
    }

    pub(crate) fn write_packet<W: WritePacket>(
        &mut self,
        sink: &mut W,
        payload: PacketPayload,
    ) -> Result<(), OutboundError>
    where
        OutboundError: From<W::Error>,
    {
        let names = self.names;
        let [first, second, third] = &mut *self.scratch;
        let written = match payload {
            PacketPayload::SystemChat { content, overlay } => {
                sink.write_packet_fallible(&ClientboundSystemChatPacket {
                    content: write_text(&content, names, first)
                        .map_err(BodyError::of::<ClientboundSystemChatPacket>)?,
                    overlay,
                })
            }
            PacketPayload::DisguisedChat(line) => {
                sink.write_packet_fallible(&ClientboundDisguisedChat {
                    message: write_text(&line.message, names, first)
                        .map_err(BodyError::of::<ClientboundDisguisedChat>)?,
                    chat_type: line.chat_type,
                    sender_name: write_text(&line.sender_name, names, second)
                        .map_err(BodyError::of::<ClientboundDisguisedChat>)?,
                    target_name: line
                        .target_name
                        .as_ref()
                        .map(|name| write_text(name, names, third))
                        .transpose()
                        .map_err(BodyError::of::<ClientboundDisguisedChat>)?,
                })
            }
            PacketPayload::PlayerCombatKill { player_id, message } => {
                sink.write_packet_fallible(&ClientboundPlayerCombatKill {
                    player_id,
                    message: written_or_empty(&message, names, first, second)
                        .map_err(BodyError::of::<ClientboundPlayerCombatKill>)?,
                })
            }
            PacketPayload::OpenScreen(screen) => {
                sink.write_packet_fallible(&ClientboundOpenScreen {
                    container_id: screen.container_id,
                    menu_type: screen.menu_type,
                    title: written_or_empty(&screen.title, names, first, second)
                        .map_err(BodyError::of::<ClientboundOpenScreen>)?,
                })
            }
            PacketPayload::CommandSuggestions(list) => {
                first.clear();
                let named = BodyError::of::<ClientboundCommandSuggestions>;
                list.id.encode(&mut *first).map_err(named)?;
                list.start.encode(&mut *first).map_err(named)?;
                list.length.encode(&mut *first).map_err(named)?;
                VarInt(
                    i32::try_from(list.suggestions.len())
                        .map_err(mcrs_minecraft_protocol::Error::other)
                        .map_err(named)?,
                )
                .encode(&mut *first)
                .map_err(named)?;
                for entry in &list.suggestions {
                    let tooltip = entry.tooltip.as_ref().and_then(|tooltip| {
                        write_text(tooltip, names, second)
                            .inspect_err(|error| warn!("a tooltip did not encode: {error:#}"))
                            .ok()
                    });
                    CommandSuggestion {
                        text: Cow::Borrowed(&entry.text),
                        tooltip,
                    }
                    .encode(&mut *first)
                    .map_err(named)?;
                }
                sink.write_packet_fallible(&EncodedBody::<ClientboundCommandSuggestions>::new(
                    first,
                ))
            }
            payload => return write_payload(sink, payload),
        };
        written.map_err(OutboundError::from)
    }

    pub(crate) fn chat_body(
        &mut self,
        chat: &UnsignedPlayerChat,
        out: &mut Vec<u8>,
    ) -> Result<Bytes, BodyError> {
        let names = self.names;
        let [first, second, third] = &mut *self.scratch;
        let named = BodyError::of::<ClientboundPlayerChat>;
        let body = PlayerChatBody {
            sender: chat.sender,
            index: VarInt(0),
            signature: None,
            content: Bounded(&chat.content),
            timestamp: chat.timestamp,
            salt: 0,
            last_seen: Bounded(Vec::new()),
            unsigned_content: chat
                .unsigned_content
                .as_ref()
                .map(|content| write_text(content, names, first))
                .transpose()
                .map_err(named)?,
            filter: FilterMask::PassThrough,
            chat_type: chat.chat_type,
            sender_name: write_text(&chat.sender_name, names, second).map_err(named)?,
            target_name: chat
                .target_name
                .as_ref()
                .map(|name| write_text(name, names, third))
                .transpose()
                .map_err(named)?,
        };
        out.clear();
        body.encode(&mut *out).map_err(named)?;
        Ok(Bytes::copy_from_slice(out))
    }
}

fn written_or_empty<'s>(
    text: &Text,
    names: &Option<RegistryNames<'_>>,
    scratch: &'s mut Vec<u8>,
    empty: &'s mut Vec<u8>,
) -> mcrs_minecraft_protocol::Result<RawText<'s>> {
    write_text(text, names, scratch).or_else(|error| {
        warn!("a text did not encode: {error:#}");
        write_text(&<Text>::default(), names, empty)
    })
}

#[derive(Default)]
pub(crate) struct PacketBuffer(pub(crate) Vec<u8>);

impl WritePacket for PacketBuffer {
    type Error = PacketError;

    fn write_packet_fallible<P>(&mut self, packet: &P) -> Result<(), PacketError>
    where
        P: Encode + Packet,
    {
        packet
            .encode_with_id(&mut self.0)
            .map_err(BodyError::of::<P>)?;
        Ok(())
    }
}

pub(crate) fn write_payload<W: WritePacket>(
    sink: &mut W,
    data: PacketPayload,
) -> Result<(), OutboundError>
where
    OutboundError: From<W::Error>,
{
    let written = match data {
        PacketPayload::LightUpdate(p) => sink.write_packet_fallible(&*p),
        PacketPayload::BlockUpdate(p) => sink.write_packet_fallible(&p),
        PacketPayload::SectionBlocksUpdate(p) => sink.write_packet_fallible(&p),
        PacketPayload::BlockEntityData(p) => sink.write_packet_fallible(&p),
        PacketPayload::BlockEvent(p) => sink.write_packet_fallible(&p),
        PacketPayload::LevelEvent(p) => sink.write_packet_fallible(&p),
        PacketPayload::BlockChangedAck(p) => sink.write_packet_fallible(&p),
        PacketPayload::BlockDestruction(p) => sink.write_packet_fallible(&p),
        PacketPayload::Disconnect { .. } => {
            return Err(BodyError::of::<ClientboundDisconnect>(
                mcrs_minecraft_protocol::Error::invalid(
                    "a disconnect reached the encoder instead of its connection",
                ),
            )
            .into());
        }
        PacketPayload::SystemChat { .. }
        | PacketPayload::DisguisedChat(_)
        | PacketPayload::PlayerChat(_)
        | PacketPayload::PlayerCombatKill { .. }
        | PacketPayload::OpenScreen(_)
        | PacketPayload::CommandSuggestions(_) => return Err(OutboundError::TextWithoutNames),
        PacketPayload::ChunkUnload(p) => sink.write_packet_fallible(&p),
        PacketPayload::EntityPosSync(p) => sink.write_packet_fallible(&p),
        PacketPayload::GameEvent(p) => sink.write_packet_fallible(&p),
        PacketPayload::PlayerLookAt(p) => sink.write_packet_fallible(&p),
        PacketPayload::PlayerAbilities(p) => sink.write_packet_fallible(&p),
        PacketPayload::ChunkLoad { .. }
        | PacketPayload::Commands { .. }
        | PacketPayload::PlayerInfo(_)
        | PacketPayload::Replication(_)
        | PacketPayload::Crowd(_)
        | PacketPayload::OwnEntityState(_)
        | PacketPayload::Scenery { .. } => return Err(OutboundError::SerializedPacket),
        PacketPayload::Ping(p) => sink.write_packet_fallible(&p),
        PacketPayload::ChunkBatchStart(p) => sink.write_packet_fallible(&p),
        PacketPayload::ChunkBatchFinished(p) => sink.write_packet_fallible(&p),
        PacketPayload::PlayerLogin(p) => sink.write_packet_fallible(&*p),
        PacketPayload::Respawn(p) => sink.write_packet_fallible(&*p),
        PacketPayload::OpLevelEntityEvent(p) => sink.write_packet_fallible(&p),
        PacketPayload::SetChunkCacheCenter(p) => sink.write_packet_fallible(&p),
        PacketPayload::SetChunkCacheRadius(p) => sink.write_packet_fallible(&p),
        PacketPayload::TabList(p) => sink.write_packet_fallible(&p),
        PacketPayload::PlayerPosition(p) => sink.write_packet_fallible(&p),
        PacketPayload::SetTime(p) => sink.write_packet_fallible(&p),
        PacketPayload::ChangeDifficulty(p) => sink.write_packet_fallible(&p),
        PacketPayload::TickingState(p) => sink.write_packet_fallible(&p),
        PacketPayload::TickingStep(p) => sink.write_packet_fallible(&p),
        PacketPayload::SetHealth(p) => sink.write_packet_fallible(&p),
        PacketPayload::HurtAnimation(p) => sink.write_packet_fallible(&p),
        PacketPayload::SetHeldSlot(p) => sink.write_packet_fallible(&p),
        PacketPayload::ContainerSetContent(p) => sink.write_packet_fallible(&p),
        PacketPayload::ContainerSetSlot(p) => sink.write_packet_fallible(&p),
        PacketPayload::SetCursorItem(p) => sink.write_packet_fallible(&p),
        PacketPayload::ContainerClose(p) => sink.write_packet_fallible(&p),
        PacketPayload::CustomPayload { channel, data } => {
            if data.len() > MAX_CLIENTBOUND_PAYLOAD {
                let error = mcrs_minecraft_protocol::Error::from(ErrorKind::TooLong {
                    len: data.len(),
                    max: MAX_CLIENTBOUND_PAYLOAD,
                });
                return Err(BodyError::of::<ClientboundCustomPayload>(error).into());
            }
            sink.write_packet_fallible(&ClientboundCustomPayload(ClientboundPayload::Raw(
                ClientboundRawPayload {
                    channel: channel.as_location(),
                    data: Bounded(RawBytes(data.as_ref())),
                },
            )))
        }
    };
    written.map_err(OutboundError::from)
}
