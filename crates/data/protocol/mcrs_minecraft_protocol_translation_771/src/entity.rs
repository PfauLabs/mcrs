use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::packet_ids::v771::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{Frame, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, DataEntry, DataPacket, Handled, OptionsLoss};
use mcrs_minecraft_protocol_translation_rules::{
    Walks, map_entity_data, map_entity_value, map_particle,
};

use crate::body::HOVERS;
use crate::stack;

pub(crate) fn entity_data(
    c: &mut Ctx<'_, ()>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (hop, session, out) = (c.hop, &mut *c.session, &mut c.out);
    let packet = DataPacket {
        target: target::SET_ENTITY_DATA,
        body: frame.body,
        untyped_from: None,
    };
    map_entity_data(hop, session, out, packet, |stacks, e, _| {
        let serializer = e.read::<VarInt>()?.value().0;
        let lost = map_entity_value(
            stacks,
            e,
            serializer,
            &HOVERS,
            Walks {
                stack: stack::down,
                particle: |stacks, e| map_particle(stacks, e, stack::down, OptionsLoss::Counted),
            },
        )?;
        stacks.count(lost);
        Ok(DataEntry::Kept)
    })?;
    Ok(Handled::Done)
}
