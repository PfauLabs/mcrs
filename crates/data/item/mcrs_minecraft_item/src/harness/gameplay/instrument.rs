use crate::Text;
use crate::component::common::WireRef;
use crate::component::{Instrument, InstrumentValue, JukeboxPlayable};
use crate::harness::{Sample, entry};
use mcrs_minecraft_core::codec::{self, is_default};
use mcrs_minecraft_registries::Ref;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_sound::SoundEventValue;
use std::sync::Arc;

impl Sample for Instrument {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        use mcrs_minecraft_nbt::{COMPOUND_ID, FLOAT_ID, INT_ID, STRING_ID};
        match &self.0 {
            Ref::Id(_) => vec![("", STRING_ID)],
            Ref::Inline(value) => {
                let mut tags = vec![
                    ("", COMPOUND_ID),
                    ("use_duration", FLOAT_ID),
                    ("range", FLOAT_ID),
                ];
                if !is_default(&value.durability_damage) {
                    tags.push(("durability_damage", INT_ID));
                }
                tags
            }
        }
    }

    fn samples() -> Vec<Self> {
        vec![
            Instrument(Ref::Id(entry("ponder_goat_horn"))),
            Instrument(Ref::Inline(Arc::new(InstrumentValue {
                sound_event: Ref::Id(
                    mcrs_minecraft_sound_key::sound_event_keys::SoundEvent::EntityItemBreak.id(),
                ),
                use_duration: 7.0,
                range: 256.0,
                durability_damage: codec::Bounded(0),
                description: Text::text("Horn"),
            }))),
            Instrument(Ref::Inline(Arc::new(InstrumentValue {
                sound_event: Ref::Inline(Arc::new(SoundEventValue {
                    sound_id: rl!("mcrs:toot").to_buf(),
                    range: Some(16.0),
                })),
                use_duration: 0.0,
                range: 1.5,
                durability_damage: codec::Bounded(3),
                description: Text::translate("instrument.mcrs.toot", Vec::new()),
            }))),
        ]
    }
}

impl Sample for JukeboxPlayable {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        vec![("", mcrs_minecraft_nbt::STRING_ID)]
    }

    fn samples() -> Vec<Self> {
        vec![JukeboxPlayable(WireRef(Ref::Id(entry("pigstep"))))]
    }
}
