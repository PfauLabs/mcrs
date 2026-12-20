use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DATA_COMPONENT_TYPE_772, DataComponentType,
};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::packet_ids::v771::play_clientbound as target;
use mcrs_minecraft_protocol_field::ENTITY_DATA_772;
use mcrs_minecraft_protocol_field::entity::METADATA_END;
use mcrs_minecraft_protocol_translation_core::{Frame, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, DownWalk, Handled};
use mcrs_minecraft_protocol_translation_rules::{Walks, map_entity_value, map_particle};

use crate::body::HOVERS;
use crate::stack;

pub(crate) fn entity_data(
    c: &mut Ctx<'_, ()>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let DownWalk {
        mut stacks,
        edits,
        out,
        ..
    } = c.down_walk();
    out.edit(edits, target::SET_ENTITY_DATA, frame.body, |e| {
        e.read::<VarInt>()?;
        while *e.read::<u8>()?.value() != METADATA_END {
            let serializer = e.read::<VarInt>()?.value().0;
            let lost = map_entity_value(
                &mut stacks,
                e,
                serializer,
                &ENTITY_DATA_772,
                DATA_COMPONENT_TYPE_772.id_u16(DataComponentType::Profile),
                &HOVERS,
                Walks {
                    stack: stack::down,
                    particle: |stacks, e| map_particle(stacks, e, stack::down),
                },
            )?;
            stacks.count(lost);
        }
        Ok(())
    })?;
    Ok(Handled::Done)
}
