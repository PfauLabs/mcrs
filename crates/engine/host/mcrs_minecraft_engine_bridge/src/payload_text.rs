use bytes::Bytes;
use mcrs_minecraft_engine_bus::{PacketPayload, UnsignedPlayerChat};
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_shape_codec::{list_tag_members, listed_nbt, write_text};
use mcrs_minecraft_protocol::common::{
    ClientboundPayload, ClientboundRawPayload, MAX_CLIENTBOUND_PAYLOAD,
};
use mcrs_minecraft_protocol::{
    Bounded, Decode, Encode, EncodedBody, ErrorKind, Packet, RawBytes, VarInt, WritePacket,
};
use mcrs_minecraft_protocol_clientbound::chat::FilterMask;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundCommandSuggestions, ClientboundCustomPayload, ClientboundDisguisedChat,
    ClientboundOpenScreen, ClientboundPlayerCombatKill, ClientboundSystemChatPacket,
    PlayerChatBody,
};
use mcrs_minecraft_protocol_field::CommandSuggestion;
use mcrs_minecraft_text::RawText;
use std::borrow::Cow;
use tracing::warn;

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
            PacketPayload::TabList(packet) => {
                self.list_raw(&mut packet.header);
                self.list_raw(&mut packet.footer);
            }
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
            | PacketPayload::PlayerPosition(_)
            | PacketPayload::PlayerLookAt(_)
            | PacketPayload::PlayerAbilities(_)
            | PacketPayload::OwnEntityState(_)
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

    fn list_raw(&mut self, raw: &mut RawText<'static>) {
        let Some(listed) = listed_nbt(raw.as_bytes(), self.names) else {
            return;
        };
        let [scratch, ..] = &mut *self.scratch;
        scratch.clear();
        let listed = listed
            .encode(&mut *scratch)
            .and_then(|()| RawText::decode(&mut scratch.as_slice()));
        match listed {
            Ok(listed) => raw.copy_from(&listed),
            Err(error) => warn!("the tags of a text stay named: {error}"),
        }
    }

    pub(crate) fn write_packet<W: WritePacket>(
        &mut self,
        sink: &mut W,
        payload: PacketPayload,
    ) -> Result<(), W::Error>
    where
        W::Error: From<mcrs_minecraft_protocol::Error>,
    {
        let names = self.names;
        let [first, second, third] = &mut *self.scratch;
        match payload {
            PacketPayload::SystemChat { content, overlay } => {
                sink.write_packet_fallible(&ClientboundSystemChatPacket {
                    content: write_text(&content, names, first)?,
                    overlay,
                })
            }
            PacketPayload::DisguisedChat(line) => {
                sink.write_packet_fallible(&ClientboundDisguisedChat {
                    message: write_text(&line.message, names, first)?,
                    chat_type: line.chat_type,
                    sender_name: write_text(&line.sender_name, names, second)?,
                    target_name: line
                        .target_name
                        .as_ref()
                        .map(|name| write_text(name, names, third))
                        .transpose()?,
                })
            }
            PacketPayload::PlayerCombatKill { player_id, message } => {
                sink.write_packet_fallible(&ClientboundPlayerCombatKill {
                    player_id,
                    message: write_text(&message, names, first)?,
                })
            }
            PacketPayload::OpenScreen(screen) => {
                sink.write_packet_fallible(&ClientboundOpenScreen {
                    container_id: screen.container_id,
                    menu_type: screen.menu_type,
                    title: write_text(&screen.title, names, first)?,
                })
            }
            PacketPayload::CommandSuggestions(list) => {
                first.clear();
                list.id.encode(&mut *first)?;
                list.start.encode(&mut *first)?;
                list.length.encode(&mut *first)?;
                VarInt(
                    i32::try_from(list.suggestions.len())
                        .map_err(mcrs_minecraft_protocol::Error::other)?,
                )
                .encode(&mut *first)?;
                for entry in &list.suggestions {
                    let tooltip = entry
                        .tooltip
                        .as_ref()
                        .map(|tooltip| write_text(tooltip, names, second))
                        .transpose()?;
                    CommandSuggestion {
                        text: Cow::Borrowed(&entry.text),
                        tooltip,
                    }
                    .encode(&mut *first)?;
                }
                sink.write_packet_fallible(&EncodedBody::<ClientboundCommandSuggestions>::new(
                    first,
                ))
            }
            payload => write_payload(sink, payload),
        }
    }

    pub(crate) fn chat_body(
        &mut self,
        chat: &UnsignedPlayerChat,
        out: &mut Vec<u8>,
    ) -> mcrs_minecraft_protocol::Result<Bytes> {
        let names = self.names;
        let [first, second, third] = &mut *self.scratch;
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
                .transpose()?,
            filter: FilterMask::PassThrough,
            chat_type: chat.chat_type,
            sender_name: write_text(&chat.sender_name, names, second)?,
            target_name: chat
                .target_name
                .as_ref()
                .map(|name| write_text(name, names, third))
                .transpose()?,
        };
        out.clear();
        body.encode(&mut *out)?;
        Ok(Bytes::copy_from_slice(out))
    }
}

#[derive(Default)]
pub(crate) struct PacketBuffer(pub(crate) Vec<u8>);

impl WritePacket for PacketBuffer {
    type Error = mcrs_minecraft_protocol::Error;

    fn write_packet_fallible<P>(&mut self, packet: &P) -> mcrs_minecraft_protocol::Result<()>
    where
        P: Encode + Packet,
    {
        packet.encode_with_id(&mut self.0)
    }
}

pub(crate) fn write_payload<W: WritePacket>(
    sink: &mut W,
    data: PacketPayload,
) -> Result<(), W::Error>
where
    W::Error: From<mcrs_minecraft_protocol::Error>,
{
    match data {
        PacketPayload::LightUpdate(p) => sink.write_packet_fallible(&*p),
        PacketPayload::BlockUpdate(p) => sink.write_packet_fallible(&p),
        PacketPayload::SectionBlocksUpdate(p) => sink.write_packet_fallible(&p),
        PacketPayload::BlockEntityData(p) => sink.write_packet_fallible(&p),
        PacketPayload::BlockEvent(p) => sink.write_packet_fallible(&p),
        PacketPayload::LevelEvent(p) => sink.write_packet_fallible(&p),
        PacketPayload::BlockChangedAck(p) => sink.write_packet_fallible(&p),
        PacketPayload::BlockDestruction(p) => sink.write_packet_fallible(&p),
        PacketPayload::Disconnect { .. } => Err(mcrs_minecraft_protocol::Error::invalid(
            "a disconnect reached the encoder instead of its connection",
        )
        .into()),
        PacketPayload::SystemChat { .. }
        | PacketPayload::DisguisedChat(_)
        | PacketPayload::PlayerChat(_)
        | PacketPayload::PlayerCombatKill { .. }
        | PacketPayload::OpenScreen(_)
        | PacketPayload::CommandSuggestions(_) => Err(mcrs_minecraft_protocol::Error::invalid(
            "a typed text reached the encoder without its names",
        )
        .into()),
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
        | PacketPayload::OwnEntityState(_) => Err(mcrs_minecraft_protocol::Error::invalid(
            "a serialized packet reached the encoder",
        )
        .into()),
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
                return Err(mcrs_minecraft_protocol::Error::from(ErrorKind::TooLong {
                    len: data.len(),
                    max: MAX_CLIENTBOUND_PAYLOAD,
                })
                .into());
            }
            let raw = RawBytes(data.as_ref());
            sink.write_packet_fallible(&ClientboundCustomPayload(ClientboundPayload::Raw(
                ClientboundRawPayload {
                    channel: channel.as_location(),
                    data: Bounded(Cow::Borrowed(&raw)),
                },
            )))
        }
    }
}
