use mcrs_minecraft_block::block_schema::PropertyValue;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_item::ItemDefinitions;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::BlockStateId;

const FIXED_ROWS: [(&str, &str); 11] = [
    ("attached_pumpkin_stem", "pumpkin_seeds"),
    ("attached_melon_stem", "melon_seeds"),
    ("tall_seagrass", "seagrass"),
    ("bamboo_sapling", "bamboo"),
    ("big_dripleaf_stem", "big_dripleaf"),
    ("kelp_plant", "kelp"),
    ("weeping_vines_plant", "weeping_vines"),
    ("twisting_vines_plant", "twisting_vines"),
    ("cave_vines_plant", "glow_berries"),
    ("potted_azalea_bush", "azalea"),
    ("potted_flowering_azalea_bush", "flowering_azalea"),
];
const CAULDRONS: [&str; 3] = ["water_cauldron", "lava_cauldron", "powder_snow_cauldron"];
const CANDLE_CAKE: &str = "candle_cake";

#[derive(Debug)]
pub struct BlockPickItems {
    by_block: Box<[Option<Id<Item>>]>,
    piston: Option<Id<Item>>,
    sticky_piston: Option<Id<Item>>,
}

impl BlockPickItems {
    #[must_use]
    pub fn new(blocks: &BlockDefinitions, items: &ItemDefinitions) -> Self {
        let mut placers: Vec<Option<Id<Item>>> = vec![None; blocks.blocks().len()];
        for item in items.iter() {
            let placed = item
                .block_placer
                .and_then(|state| blocks.block_index(state));
            if let Some(slot) = placed.and_then(|block| placers.get_mut(block.index())) {
                slot.get_or_insert(item.id);
            }
        }
        let item_named = |name: &str| items.id_of(&format!("minecraft:{name}"));
        let placer_of = |name: &str| {
            let block = blocks.id_of(&format!("minecraft:{name}"))?;
            placers.get(block.index()).copied().flatten()
        };
        let by_block = blocks
            .blocks()
            .iter()
            .zip(&placers)
            .map(|(entry, placer)| {
                let name = entry.identifier.as_str().strip_prefix("minecraft:")?;
                let fixed = FIXED_ROWS
                    .iter()
                    .find(|(block, _)| *block == name)
                    .map(|(_, item)| *item);
                let cake = name == CANDLE_CAKE || name.ends_with(&format!("_{CANDLE_CAKE}"));
                if let Some(item) = fixed {
                    return item_named(item);
                }
                if cake {
                    return item_named("cake");
                }
                if CAULDRONS.contains(&name) {
                    return item_named("cauldron");
                }
                if let Some(plant) = name.strip_prefix("potted_") {
                    return placer_of(plant);
                }
                if placer.is_some() {
                    return *placer;
                }
                name.contains("wall_")
                    .then(|| placer_of(&name.replacen("wall_", "", 1)))
                    .flatten()
            })
            .collect();
        Self {
            by_block,
            piston: item_named("piston"),
            sticky_piston: item_named("sticky_piston"),
        }
    }

    #[must_use]
    pub fn item_of(&self, blocks: &BlockDefinitions, state: BlockStateId) -> Option<Id<Item>> {
        let block = blocks.block_index(state)?;
        if block == Block::PistonHead.id() {
            let kind = blocks.owner(state)?.value_of(state, "type");
            return match kind {
                Some(PropertyValue::Str(kind)) if kind.as_ref() == "sticky" => self.sticky_piston,
                _ => self.piston,
            };
        }
        self.by_block.get(block.index()).copied().flatten()
    }
}
