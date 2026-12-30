use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::play_clientbound;
use mcrs_minecraft_protocol_translation_core::{EntityHead, Frame, RecentEntities, split_id};

const ABOUT_ONE_ENTITY: [i32; 6] = [
    play_clientbound::SET_ENTITY_DATA,
    play_clientbound::SET_EQUIPMENT,
    play_clientbound::SET_PASSENGERS,
    play_clientbound::UPDATE_ATTRIBUTES,
    play_clientbound::ROTATE_HEAD,
    play_clientbound::SET_ENTITY_MOTION,
];

#[derive(Clone, Copy, Debug, Default)]
pub struct Introduction {
    recent: RecentEntities,
}

impl Introduction {
    pub(crate) fn packets() -> impl Iterator<Item = i32> {
        [
            play_clientbound::BUNDLE_DELIMITER,
            play_clientbound::ADD_ENTITY,
        ]
        .into_iter()
        .chain(ABOUT_ONE_ENTITY)
    }

    pub fn joins(&mut self, packet: &[u8]) -> bool {
        split_id(packet).is_ok_and(|frame| self.joins_frame(frame))
    }

    pub(crate) fn joins_frame(&mut self, frame: Frame<'_>) -> bool {
        match frame.id {
            play_clientbound::BUNDLE_DELIMITER => true,
            play_clientbound::ADD_ENTITY => EntityHead::read(frame.body).is_ok_and(|head| {
                self.recent.add(&head);
                true
            }),
            id if ABOUT_ONE_ENTITY.contains(&id) => {
                let mut body = frame.body;
                VarInt::decode(&mut body)
                    .is_ok_and(|VarInt(entity)| self.recent.entity_type(entity).is_some())
            }
            _ => false,
        }
    }

    pub(crate) fn last_type(&self) -> Option<u32> {
        self.recent.last_type()
    }
}
