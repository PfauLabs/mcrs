use crate::component::BreakSound;
use crate::harness::{Sample, entry};
use mcrs_minecraft_registries::{Ref, Resolved};
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_sound::{Sound, SoundEventValue, SoundRange};
use std::sync::Arc;

impl Sample for BreakSound {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        sound_holder_tags(&self.0)
    }

    fn samples() -> Vec<Self> {
        sound_holder_samples().into_iter().map(BreakSound).collect()
    }
}

fn sound_holder_tags(sound: &Sound<Resolved>) -> Vec<(&'static str, u8)> {
    use mcrs_minecraft_nbt::{COMPOUND_ID, FLOAT_ID, STRING_ID};
    match sound {
        Ref::Id(_) => vec![("", STRING_ID)],
        Ref::Inline(event) => {
            let mut tags = vec![("", COMPOUND_ID), ("sound_id", STRING_ID)];
            if event.range.0.is_some() {
                tags.push(("range", FLOAT_ID));
            }
            tags
        }
    }
}

fn sound_holder_samples() -> Vec<Sound<Resolved>> {
    vec![
        Ref::Id(entry("entity.item.break")),
        Ref::Inline(Arc::new(SoundEventValue {
            sound_id: rl!("mcrs:custom").to_buf(),
            range: SoundRange(None),
        })),
        Ref::Inline(Arc::new(SoundEventValue {
            sound_id: rl!("mcrs:custom").to_buf(),
            range: SoundRange(Some(12.5)),
        })),
    ]
}
