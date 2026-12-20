use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DATA_COMPONENT_TYPE_772, DataComponentType,
};
use mcrs_minecraft_item_shape::SHAPES_772;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::packet_ids::v771::play_clientbound as target;
use mcrs_minecraft_protocol_field::entity::METADATA_END;
use mcrs_minecraft_protocol_field::{ENTITY_DATA_772, IdValue};
use mcrs_minecraft_protocol_translation_core::{Frame, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::entity_value;
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, Stacks};

use crate::body::HOVERS;
use crate::particle::particle;
use crate::stack;

pub(crate) fn entity_data(
    c: &mut Ctx<'_, ()>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (hop, session, out, body) = (c.hop, &mut *c.session, &mut c.out, frame.body);
    let mut input = body;
    VarInt::decode(&mut input).map_err(|_| MALFORMED)?;
    let mut degraded = 0u64;
    let mut stacks = Stacks::new(
        &hop.down,
        &session.writer_facts.get().holder_ids,
        &mut degraded,
    );
    let down = stacks.remaps();
    out.edit(&mut session.edits, target::SET_ENTITY_DATA, body, |e| {
        e.read::<VarInt>()?;
        while *e.read::<u8>()?.value() != METADATA_END {
            let serializer = e.read::<VarInt>()?.value().0;
            let lost = entity_value(
                e,
                &ENTITY_DATA_772,
                serializer,
                &HOVERS,
                |e, value| match value {
                    IdValue::Stack => stack::down(&mut stacks, e),
                    IdValue::Profile => {
                        let mut rest = e.rest();
                        let profile = DATA_COMPONENT_TYPE_772
                            .id_u16(DataComponentType::Profile)
                            .ok_or(MALFORMED)?;
                        SHAPES_772
                            .check(ComponentType(profile), &mut rest, 0)
                            .map_err(|_| MALFORMED)?;
                        e.read_to(rest).map(drop)
                    }
                    IdValue::BlockState => e.map_var_int(&down.block_state).map(drop),
                    IdValue::OptionalBlockState => e.map_optional_block_state(&down.block_state),
                    IdValue::Particle => particle(&mut stacks, e),
                },
            )?;
            stacks.count(lost);
        }
        Ok(())
    })?;
    session.count_degraded(degraded);
    Ok(Handled::Done)
}
