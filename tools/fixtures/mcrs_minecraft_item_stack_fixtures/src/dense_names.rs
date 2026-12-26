use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_resource::ResourceLocation;

use crate::names::tag_id_of;
use crate::names::tag_name_of;

pub struct DenseNames;

impl DenseNames {
    fn paths(table: NameTable) -> &'static [&'static str] {
        match table {
            NameTable::Item => &["air", "stone", "diamond_sword"],
            NameTable::Enchantment => &["sharpness", "unbreaking"],
            NameTable::Attribute => &["attack_damage"],
            NameTable::Block => &["stone", "dirt"],
            NameTable::DataComponentType => &[
                "max_stack_size",
                "damage",
                "entity_data",
                "block_entity_data",
                "max_damage",
                "unbreakable",
                "enchantments",
                "attribute_modifiers",
                "tooltip_display",
                "rarity",
                "custom_name",
                "item_name",
                "lore",
                "painting/variant",
                "item_model",
                "dyed_color",
                "custom_model_data",
                "block_state",
                "trim",
                "potion_contents",
                "food",
                "tool",
                "map_decorations",
                "lodestone_tracker",
                "custom_data",
                "instrument",
                "suspicious_stew_effects",
                "ominous_bottle_amplifier",
                "map_id",
                "profile",
                "enchantment_glint_override",
                "bees",
                "charged_projectiles",
                "bundle_contents",
            ],
            NameTable::MapDecorationType => &["player", "red_x", "target_x", "banner_red"],
            NameTable::SoundEvent => &["item.armor.equip_iron", "entity.item.break"],
            NameTable::EntityType => &["pig", "zombie"],
            NameTable::MobEffect => &["speed", "slowness", "haste"],
            NameTable::Potion => &["water"],
            NameTable::TrimMaterial => &["amethyst"],
            NameTable::TrimPattern => &["bolt", "coast"],
            NameTable::Instrument => &["ponder_goat_horn"],
            _ => &[],
        }
    }
}

impl NameLookup for DenseNames {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        if name.namespace() != "minecraft" {
            return None;
        }
        let index = Self::paths(table)
            .iter()
            .position(|path| *path == name.path())?;
        u16::try_from(index).ok()
    }

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        let path = Self::paths(table).get(usize::from(id))?;
        ResourceLocation::new("minecraft", path).ok()
    }

    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        tag_id_of(table, name)
    }

    fn tag_name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        tag_name_of(table, id)
    }

    fn lists_tags(&self) -> bool {
        false
    }

    fn tag_members(&self, _table: NameTable, _id: u16) -> Option<&[u16]> {
        None
    }
}
