use alloc::vec::Vec;

use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol::{ConnectionState, PacketSide};
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::play_clientbound;
use mcrs_minecraft_protocol_field::EntityDataValue;
use mcrs_minecraft_protocol_field::entity::METADATA_END;
use mcrs_minecraft_protocol_translation_core::{
    Domain, HopContext, MALFORMED, Records, Remap, Schema, SessionState, TranslateError,
};
use mcrs_minecraft_wire::{Decode, Encode, VarInt, VarLong};

use mcrs_minecraft_protocol_translation_rules::{hop_type, native_type};

const INDICES: usize = 32;

#[derive(Clone, Copy, Debug)]
struct Serializer {
    target: i32,
    value: EntityDataValue,
}

#[derive(Clone, Debug)]
pub(crate) struct EntityDataPlan {
    target: i32,
    indices: Vec<[Option<u8>; INDICES]>,
    serializers: Vec<Option<Serializer>>,
}

impl EntityDataPlan {
    #[must_use]
    pub(crate) fn new<'r>(
        route: impl Iterator<Item = (fn(EntityType, u8) -> Option<u8>, &'r HopContext)> + Clone,
    ) -> Option<Self> {
        let (_, last) = route.clone().last()?;
        let packet = Domain::Packets(ConnectionState::Game, PacketSide::Clientbound);
        let id = u32::try_from(play_clientbound::SET_ENTITY_DATA).ok()?;
        let target = Remap::new(Schema::native(), last.older, packet).ok()?;
        let (_, first) = route.clone().next()?;
        let indices = (0u32..).map_while(|native| {
            let native = u16::try_from(native).ok()?;
            EntityType::from_protocol_id(native).map(|_| u32::from(native))
        });
        let indices = indices.map(|native| {
            core::array::from_fn(|index| {
                let index = u8::try_from(index).ok()?;
                route.clone().try_fold(index, |index, (rule, hop)| {
                    rule(hop_type(hop, native).ok()?, index)
                })
            })
        });
        let source = first.down.from.entity_data;
        let serializers = (0i32..).map_while(|id| source.value(id).map(|value| (id, value)));
        let serializers = serializers.map(|(id, value)| {
            let target = route.clone().try_fold(id, |id, (_, hop)| {
                hop.down
                    .from
                    .entity_data
                    .convert(id, &hop.down.to.entity_data)
            })?;
            Some(Serializer { target, value })
        });
        Some(Self {
            target: i32::try_from(target.get(id)?).ok()?,
            indices: indices.collect(),
            serializers: serializers.collect(),
        })
    }

    pub(crate) fn write(&self, session: &SessionState, body: &[u8], out: &mut Records<'_>) -> bool {
        out.write(self.target, |out| self.entries(session, body, out))
            .is_ok()
    }

    fn entries(
        &self,
        session: &SessionState,
        body: &[u8],
        out: &mut Vec<u8>,
    ) -> Result<(), TranslateError> {
        let mut input = body;
        let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        let indices = native_type(session, entity)
            .and_then(|kind| self.indices.get(usize::try_from(kind).ok()?))
            .ok_or(TranslateError::Internal)?;
        let head = body.len().saturating_sub(input.len());
        out.extend_from_slice(body.get(..head).ok_or(TranslateError::Internal)?);
        loop {
            if input.first() == Some(&METADATA_END) {
                out.extend_from_slice(input);
                return Ok(());
            }
            let index = u8::decode(&mut input).map_err(|_| MALFORMED)?;
            let index = indices.get(usize::from(index)).copied().flatten();
            out.push(index.ok_or(MALFORMED)?);
            let mut start = input;
            let source = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
            let row = usize::try_from(source).map_err(|_| MALFORMED)?;
            let serializer = self.serializers.get(row).copied().flatten();
            let Serializer { target, value } = serializer.ok_or(MALFORMED)?;
            if target != source {
                VarInt(target)
                    .encode(&mut *out)
                    .map_err(|_| TranslateError::Internal)?;
                start = input;
            }
            skip(value, &mut input)?;
            let length = start.len().saturating_sub(input.len());
            out.extend_from_slice(start.get(..length).ok_or(TranslateError::Internal)?);
        }
    }
}

fn skip(value: EntityDataValue, input: &mut &[u8]) -> Result<(), TranslateError> {
    let fixed = match value {
        EntityDataValue::Bool => 1,
        EntityDataValue::Fixed(len) => len,
        EntityDataValue::OptionalFixed(len) => match u8::decode(input).map_err(|_| MALFORMED)? {
            0 => 0,
            _ => len,
        },
        EntityDataValue::OptionalText if input.first() == Some(&0) => 1,
        EntityDataValue::VarInt => {
            VarInt::decode(input).map_err(|_| MALFORMED)?;
            0
        }
        EntityDataValue::VarInts(count) => {
            for _ in 0..count {
                VarInt::decode(input).map_err(|_| MALFORMED)?;
            }
            0
        }
        EntityDataValue::VarLong => {
            VarLong::decode(input).map_err(|_| MALFORMED)?;
            0
        }
        EntityDataValue::String => {
            <&[u8]>::decode(input).map_err(|_| MALFORMED)?;
            0
        }
        EntityDataValue::OptionalText
        | EntityDataValue::Text
        | EntityDataValue::Compound
        | EntityDataValue::InlinePaintingVariant
        | EntityDataValue::Particles
        | EntityDataValue::OptionalGlobalPos
        | EntityDataValue::Id(_) => return Err(MALFORMED),
    };
    *input = input.get(fixed..).ok_or(MALFORMED)?;
    Ok(())
}
