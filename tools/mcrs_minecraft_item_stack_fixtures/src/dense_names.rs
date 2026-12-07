use mcrs_minecraft_item_stack::NameLookup;
use mcrs_minecraft_item_stack::NameTable;
use mcrs_minecraft_resource::ResourceLocation;

pub struct DenseNames;

impl DenseNames {
    fn paths(table: NameTable) -> &'static [&'static str] {
        match table {
            NameTable::Item => &["air", "stone", "diamond_sword"],
            NameTable::Enchantment => &["sharpness", "unbreaking"],
            NameTable::Attribute => &["attack_damage"],
            NameTable::Block => &["stone", "dirt"],
            NameTable::BlockTag => &["mineable/pickaxe"],
            NameTable::ComponentType => &[
                "max_stack_size",
                "damage",
                "entity_data",
                "block_entity_data",
            ],
            NameTable::MapDecorationType => &["player", "red_x", "target_x", "banner_red"],
            NameTable::SoundEvent => &["item.armor.equip_iron", "entity.item.break"],
            NameTable::EntityType => &["pig", "zombie"],
            NameTable::EntityTypeTag => &["skeletons"],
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
}
