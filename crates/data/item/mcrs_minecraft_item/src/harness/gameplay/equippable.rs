use crate::component::Equippable;
use crate::harness::{Sample, entry, list_set, one_set, tag_set};
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_nbt::{BYTE_ID, COMPOUND_ID, FLOAT_ID, STRING_ID};
use mcrs_minecraft_registries::Ref;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_sound::{SoundEventValue, SoundRange};
use std::sync::Arc;

impl Sample for Equippable {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", COMPOUND_ID), ("slot", STRING_ID)];
        if self.asset_id.is_some() {
            tags.push(("asset_id", STRING_ID));
        }
        if !self.dispensable {
            tags.push(("dispensable", BYTE_ID));
        }
        if self.can_be_sheared {
            tags.push(("can_be_sheared", BYTE_ID));
        }
        match &self.shearing_sound {
            Some(Ref::Inline(event)) if event.range.0.is_some() => tags.extend([
                ("shearing_sound", COMPOUND_ID),
                ("shearing_sound.sound_id", STRING_ID),
                ("shearing_sound.range", FLOAT_ID),
            ]),
            Some(Ref::Inline(_)) => tags.push(("shearing_sound", COMPOUND_ID)),
            Some(Ref::Id(_)) => tags.push(("shearing_sound", STRING_ID)),
            None => {}
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            Equippable::new(EquipmentSlot::Head),
            Equippable {
                slot: EquipmentSlot::OffHand,
                equip_sound: Some(Ref::Id(entry("item.armor.equip_iron"))),
                asset_id: Some(rl!("minecraft:iron").to_buf()),
                camera_overlay: Some(rl!("minecraft:misc/pumpkinblur").to_buf()),
                allowed_entities: Some(list_set(&["zombie", "pig"])),
                dispensable: false,
                swappable: false,
                damage_on_hurt: false,
                equip_on_interact: true,
                can_be_sheared: true,
                shearing_sound: Some(Ref::Inline(Arc::new(SoundEventValue {
                    sound_id: rl!("mcrs:snip").to_buf(),
                    range: SoundRange(Some(3.5)),
                }))),
            },
            Equippable {
                allowed_entities: Some(tag_set("skeletons")),
                ..Equippable::new(EquipmentSlot::Saddle)
            },
            Equippable {
                equip_sound: Some(Ref::Inline(Arc::new(SoundEventValue {
                    sound_id: rl!("mcrs:equip").to_buf(),
                    range: SoundRange(None),
                }))),
                allowed_entities: Some(one_set("pig")),
                ..Equippable::new(EquipmentSlot::Body)
            },
        ]
    }
}
