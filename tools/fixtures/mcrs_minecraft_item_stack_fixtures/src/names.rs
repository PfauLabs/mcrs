use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_resource::ResourceLocation;

use crate::COMPONENT_TYPES;

#[derive(Clone, Copy)]
enum Numbering {
    Recorded,
    Indexed,
}

pub struct Names;

pub struct IndexedNames;

fn entries(numbering: Numbering, table: NameTable) -> impl Iterator<Item = (u16, &'static str)> {
    let listed: &'static [(u16, &'static str)] = match table {
        NameTable::Item => &[
            (0, "air"),
            (1, "stone"),
            (678, "shulker_box"),
            (1030, "apple"),
            (1032, "arrow"),
            (1035, "diamond"),
            (1036, "emerald"),
            (1073, "diamond_sword"),
            (1418, "firework_rocket"),
        ],
        NameTable::Enchantment => &[(33, "sharpness"), (40, "unbreaking")],
        NameTable::Attribute => match numbering {
            Numbering::Recorded => &[(1, "armor"), (3, "attack_damage"), (30, "scale")],
            Numbering::Indexed => &[(0, "attack_damage")],
        },
        NameTable::Block => match numbering {
            Numbering::Recorded => &[(1, "stone"), (9, "dirt")],
            Numbering::Indexed => &[(0, "stone"), (1, "dirt")],
        },
        NameTable::SoundEvent => &[
            (50, "item.armor.equip_generic"),
            (52, "item.armor.equip_iron"),
            (653, "entity.item.break"),
            (999, "item.shears.snip"),
        ],
        NameTable::EntityType => &[(11, "bee"), (30, "cow"), (103, "pig"), (156, "zombie")],
        NameTable::Instrument => &[(4, "ponder_goat_horn")],
        NameTable::BannerPattern => &[(4, "creeper")],
        NameTable::Potion => match numbering {
            Numbering::Recorded => &[(13, "swiftness")],
            Numbering::Indexed => &[],
        },
        NameTable::PaintingVariant => &[(0, "alban"), (1, "aztec"), (24, "kebab")],
        _ => &[],
    };
    let indexed: &'static [&'static str] = match table {
        NameTable::DataComponentType => &COMPONENT_TYPES,
        NameTable::MapDecorationType => &["player", "red_x", "target_x", "banner_red"],
        NameTable::MobEffect => &["speed", "slowness", "haste"],
        NameTable::Potion => &["water"],
        NameTable::TrimMaterial => &["amethyst"],
        NameTable::TrimPattern => &["bolt", "coast"],
        _ => &[],
    };
    listed
        .iter()
        .copied()
        .chain((0..).zip(indexed.iter().copied()))
}

fn tag_paths(table: NameTable) -> &'static [&'static str] {
    match table {
        NameTable::Block => &["mineable/pickaxe"],
        NameTable::EntityType => &["skeletons"],
        _ => &[],
    }
}

pub(crate) fn tag_id_of(table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
    if name.namespace() != "minecraft" {
        return None;
    }
    let index = tag_paths(table)
        .iter()
        .position(|path| *path == name.path())?;
    u16::try_from(index).ok()
}

pub(crate) fn tag_name_of(table: NameTable, id: u16) -> Option<ResourceLocation<'static>> {
    let path = tag_paths(table).get(usize::from(id))?;
    ResourceLocation::new("minecraft", path).ok()
}

fn id_of(numbering: Numbering, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
    if name.namespace() != "minecraft" {
        return None;
    }
    entries(numbering, table)
        .find(|(_, path)| *path == name.path())
        .map(|(id, _)| id)
}

fn name_of(numbering: Numbering, table: NameTable, id: u16) -> Option<ResourceLocation<'static>> {
    let (_, path) = entries(numbering, table).find(|(entry, _)| *entry == id)?;
    ResourceLocation::new("minecraft", path).ok()
}

impl NameLookup for Names {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        id_of(Numbering::Recorded, table, name)
    }

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        name_of(Numbering::Recorded, table, id)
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

impl NameLookup for IndexedNames {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        id_of(Numbering::Indexed, table, name)
    }

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        name_of(Numbering::Indexed, table, id)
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
