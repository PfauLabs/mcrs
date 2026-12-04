use crate::Text;
use crate::component::common::EquipmentSlotGroup;
use crate::component::{
    AttributeDisplay, AttributeEntry, AttributeModifierValue, AttributeModifiers,
};
use crate::harness::{Sample, entry};
use mcrs_minecraft_entity_attribute::ModifierOperation;
use mcrs_minecraft_nbt::LIST_ID;
use mcrs_minecraft_resource::{ResourceLocation, rl};
use mcrs_minecraft_text::IntoText;

impl Sample for AttributeModifiers {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        vec![("", LIST_ID)]
    }

    fn samples() -> Vec<Self> {
        let entry =
            |path: &str, id: ResourceLocation<'static>, amount: f64, operation, slot, display| {
                AttributeEntry {
                    attribute: entry(path),
                    modifier: AttributeModifierValue {
                        id: id.to_buf(),
                        amount,
                        operation,
                    },
                    slot,
                    display,
                }
            };
        vec![
            AttributeModifiers::default(),
            AttributeModifiers(vec![entry(
                "attack_damage",
                rl!("mcrs:base_attack_damage"),
                7.0,
                ModifierOperation::AddValue,
                EquipmentSlotGroup::Any,
                AttributeDisplay::Default,
            )]),
            AttributeModifiers(vec![
                entry(
                    "armor",
                    rl!("mcrs:armor"),
                    -0.5,
                    ModifierOperation::AddMultipliedTotal,
                    EquipmentSlotGroup::Head,
                    AttributeDisplay::Hidden,
                ),
                entry(
                    "attack_damage",
                    rl!("mcrs:dmg"),
                    1.5,
                    ModifierOperation::AddMultipliedBase,
                    EquipmentSlotGroup::Saddle,
                    AttributeDisplay::Override {
                        value: Text::text("shown"),
                    },
                ),
                entry(
                    "armor",
                    rl!("mcrs:styled"),
                    2.0,
                    ModifierOperation::AddValue,
                    EquipmentSlotGroup::Armor,
                    AttributeDisplay::Override {
                        value: "styled".bold(),
                    },
                ),
            ]),
        ]
    }
}
