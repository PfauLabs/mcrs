use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_entity::CAMPFIRE_SLOTS;
use mcrs_minecraft_item::ItemDefinitions;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::SavedError;
use mcrs_minecraft_item_stack_saved::read_saved_template;
use mcrs_minecraft_item_stack_saved::read_slot;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_nbt::CompoundRef;
use mcrs_minecraft_nbt::ListRef;
use mcrs_minecraft_nbt::NbtCompound;
use mcrs_minecraft_nbt::NbtTag;
use mcrs_minecraft_nbt::TagRef;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::BlockStateId;
use std::collections::BTreeMap;

const BLOCK_STATE: &str = "minecraft:block_state";
const CONTAINER: &str = "minecraft:container";
const CONTAINER_LOOT: &str = "minecraft:container_loot";
const BLOCK_ENTITY_DATA: &str = "minecraft:block_entity_data";
const NAME: (&str, &str) = ("CustomName", "minecraft:custom_name");
const LOCK: (&str, &str) = ("lock", "minecraft:lock");
const ITEMS: (&str, &str) = ("Items", CONTAINER);
const LOOT: (&str, &str) = ("LootTable", CONTAINER_LOOT);
const SEED: &str = "LootTableSeed";

type Keys = &'static [(&'static str, &'static str)];

const TYPES: &[(&[&str], Keys)] = &[
    (
        &[
            "chest",
            "trapped_chest",
            "barrel",
            "dispenser",
            "dropper",
            "hopper",
            "shulker_box",
            "crafter",
        ],
        &[NAME, LOCK, ITEMS, LOOT],
    ),
    (
        &["furnace", "smoker", "blast_furnace", "brewing_stand"],
        &[NAME, LOCK, ITEMS],
    ),
    (&["beacon"], &[NAME, LOCK]),
    (&["enchanting_table", "command_block"], &[NAME]),
    (
        &["banner"],
        &[NAME, ("patterns", "minecraft:banner_patterns")],
    ),
    (
        &["skull"],
        &[
            ("custom_name", "minecraft:custom_name"),
            ("profile", "minecraft:profile"),
            ("note_block_sound", "minecraft:note_block_sound"),
        ],
    ),
    (
        &["sign", "hanging_sign"],
        &[
            ("front_text", "minecraft:sign_text_front"),
            ("back_text", "minecraft:sign_text_back"),
            ("is_waxed", "minecraft:waxed"),
        ],
    ),
    (&["beehive"], &[("bees", "minecraft:bees")]),
    (
        &["decorated_pot"],
        &[("sherds", "minecraft:pot_decorations"), ("item", CONTAINER)],
    ),
    (&["campfire", "chiseled_bookshelf", "shelf"], &[ITEMS]),
];

const COMMAND_BLOCK_STATE_KEYS: [&str; 2] = ["powered", "conditionMet"];
const POT_DECORATIONS: (&str, &str) = ("sherds", "minecraft:pot_decorations");

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DataCopy {
    Without,
    With,
}

pub(crate) struct PickNames<'a> {
    pub(crate) blocks: &'a BlockDefinitions,
    pub(crate) items: &'a ItemDefinitions,
    pub(crate) table: &'a ItemTable,
    pub(crate) registries: &'a Registries,
}

pub(crate) fn needs_block_entity(block: &str, copy: DataCopy) -> bool {
    copy == DataCopy::With
        || block.ends_with("banner")
        || block.ends_with("copper_golem_statue")
        || block == "decorated_pot"
}

impl PickNames<'_> {
    pub(crate) fn stack(
        &self,
        item: Id<Item>,
        state: BlockStateId,
        entity: Option<CompoundRef<'_>>,
        copy: DataCopy,
    ) -> Result<ItemStack, SavedError> {
        let plain = ItemStack::new(Kind(item.number()), Count::ONE);
        let Some(identifier) = self.items.get(item).map(|entry| entry.identifier.as_str()) else {
            return Ok(plain);
        };
        let names = RegistryNames::new(self.registries, self.table);
        let probe = Probe {
            identifier,
            names: &names,
        };
        let components = self.components(&probe, state, entity, copy);
        if components.is_empty() {
            return Ok(plain);
        }
        let template = read_saved_template(&probe.saved(components), &names)?;
        Ok(ItemStack::normalize(template, &names))
    }

    fn components(
        &self,
        probe: &Probe,
        state: BlockStateId,
        entity: Option<CompoundRef<'_>>,
        copy: DataCopy,
    ) -> NbtCompound {
        let mut components = NbtCompound::new();
        let Some(block) = self.blocks.owner(state) else {
            return components;
        };
        let name = block
            .identifier
            .as_str()
            .strip_prefix("minecraft:")
            .unwrap_or_else(|| block.identifier.as_str());
        if let Some(property) = state_property(name, copy)
            && let Some(value) = block.value_of(state, property)
        {
            let mut held = NbtCompound::new();
            held.insert(property, value.to_text());
            components.insert(BLOCK_STATE, held);
        }
        let Some(entity) = entity else {
            return components;
        };
        let kind = entity.get_str("id").unwrap_or_default();
        let kind = kind.strip_prefix("minecraft:").unwrap_or(&kind);
        let keys = TYPES
            .iter()
            .find(|(types, _)| types.contains(&kind))
            .map_or(&[][..], |(_, keys)| keys);
        match copy {
            DataCopy::With => {
                let slot_count = block
                    .container_slots
                    .map(usize::from)
                    .or_else(|| (kind == "campfire").then_some(CAMPFIRE_SLOTS))
                    .unwrap_or_default();
                copy_all(probe, entity, kind, keys, slot_count, &mut components);
            }
            DataCopy::Without if name == "decorated_pot" => {
                copy_keys(probe, entity, &[POT_DECORATIONS], 0, &mut components);
            }
            DataCopy::Without if name.ends_with("banner") => {
                copy_kept(probe, entity, &mut components);
                copy_keys(probe, entity, keys, 0, &mut components);
            }
            DataCopy::Without if name.ends_with("copper_golem_statue") => {
                copy_kept(probe, entity, &mut components);
            }
            DataCopy::Without => {}
        }
        components
    }
}

struct Probe<'a> {
    identifier: &'a str,
    names: &'a RegistryNames<'a>,
}

impl Probe<'_> {
    fn saved(&self, components: NbtCompound) -> NbtTag {
        let mut saved = NbtCompound::new();
        saved.insert("id", self.identifier.to_owned());
        saved.insert("count", 1);
        saved.insert("components", components);
        NbtTag::Compound(saved)
    }

    fn accepts(&self, component: &str, value: NbtTag) -> bool {
        let mut held = NbtCompound::new();
        held.insert(component, value);
        read_saved_template(&self.saved(held), self.names).is_ok()
    }

    fn put(&self, components: &mut NbtCompound, component: &str, value: NbtTag) {
        if self.accepts(component, value.clone()) {
            components.insert(component, value);
        }
    }

    fn accepted(&self, component: &str, elements: ListRef<'_>) -> Vec<NbtTag> {
        elements
            .iter()
            .filter(|element| self.accepts(component, NbtTag::from(vec![element.to_tag()])))
            .map(TagRef::to_tag)
            .collect()
    }
}

fn state_property(block: &str, copy: DataCopy) -> Option<&'static str> {
    match block {
        "light" => Some("level"),
        "test_block" => Some("mode"),
        "beehive" | "bee_nest" if copy == DataCopy::With => Some("honey_level"),
        _ if block.ends_with("copper_golem_statue") => Some("copper_golem_pose"),
        _ => None,
    }
}

fn copy_all(
    probe: &Probe,
    entity: CompoundRef<'_>,
    kind: &str,
    keys: Keys,
    slot_count: usize,
    components: &mut NbtCompound,
) {
    let mut data = NbtCompound::new();
    for (key, value) in entity.iter() {
        let key = key.as_str();
        let removed = matches!(&*key, "id" | "x" | "y" | "z" | "components")
            || keys.iter().any(|(listed, _)| key == *listed)
            || (keys.contains(&LOOT) && key == SEED)
            || (kind == "command_block" && COMMAND_BLOCK_STATE_KEYS.contains(&&*key));
        if !removed {
            data.insert(&*key, value.to_tag());
        }
    }
    if !data.is_empty() {
        if let Some(id) = entity.get_str("id") {
            data.insert("id", id.into_owned());
        }
        components.insert(BLOCK_ENTITY_DATA, data);
    }
    copy_kept(probe, entity, components);
    copy_keys(probe, entity, keys, slot_count, components);
}

fn copy_kept(probe: &Probe, entity: CompoundRef<'_>, components: &mut NbtCompound) {
    if let Some(kept) = entity.get_compound("components") {
        for (name, value) in kept.iter() {
            probe.put(components, &name.as_str(), value.to_tag());
        }
    }
}

fn copy_keys(
    probe: &Probe,
    entity: CompoundRef<'_>,
    keys: Keys,
    slot_count: usize,
    components: &mut NbtCompound,
) {
    for &(key, component) in keys {
        let value = entity.get(key);
        match key {
            "Items" => {
                let slots = value
                    .and_then(TagRef::as_list)
                    .into_iter()
                    .flat_map(ListRef::iter)
                    .filter_map(slot_entry)
                    .filter(|(slot, _)| usize::from(*slot) < slot_count)
                    .collect();
                put_slots(probe, components, component, slots);
            }
            "item" => {
                let slots = value.map(|item| (0, item.to_tag())).into_iter().collect();
                put_slots(probe, components, component, slots);
            }
            "LootTable" => {
                let Some(table) = value else { continue };
                let mut loot = NbtCompound::new();
                loot.insert("loot_table", table.to_tag());
                if let Some(TagRef::Long(seed)) = entity.get(SEED)
                    && seed != 0
                {
                    loot.insert("seed", seed);
                }
                probe.put(components, component, NbtTag::Compound(loot));
            }
            "lock" => {
                if let Some(lock) = value
                    && lock.as_compound().is_none_or(|held| !held.is_empty())
                {
                    probe.put(components, component, lock.to_tag());
                }
            }
            "is_waxed" => {
                if matches!(entity.get(key), Some(TagRef::Byte(waxed)) if waxed != 0) {
                    components.insert(component, NbtCompound::new());
                }
            }
            "sherds" => {
                let decorations = value
                    .filter(|sherds| probe.accepts(component, sherds.to_tag()))
                    .map_or_else(|| NbtTag::Compound(NbtCompound::new()), TagRef::to_tag);
                components.insert(component, decorations);
            }
            "bees" | "patterns" => match value {
                Some(TagRef::List(elements)) => {
                    components.insert(component, NbtTag::from(probe.accepted(component, elements)));
                }
                Some(other) => probe.put(components, component, other.to_tag()),
                None => {}
            },
            _ => {
                if let Some(value) = value {
                    probe.put(components, component, value.to_tag());
                }
            }
        }
    }
}

fn slot_entry(tag: TagRef<'_>) -> Option<(u8, NbtTag)> {
    let stack = tag.as_compound()?;
    let slot = match stack.get("Slot").and_then(TagRef::as_number) {
        None => 0,
        Some(number) => read_slot(number)?,
    };
    let mut item = NbtCompound::new();
    for (key, value) in stack.iter() {
        if key != "Slot" {
            item.insert(&*key.as_str(), value.to_tag());
        }
    }
    Some((slot, NbtTag::Compound(item)))
}

fn put_slots(
    probe: &Probe,
    components: &mut NbtCompound,
    component: &str,
    slots: Vec<(u8, NbtTag)>,
) {
    let entries: BTreeMap<u8, NbtTag> = slots
        .into_iter()
        .map(|(slot, item)| {
            let mut entry = NbtCompound::new();
            entry.insert("slot", i32::from(slot));
            entry.insert("item", item);
            (slot, NbtTag::Compound(entry))
        })
        .filter(|(_, entry)| probe.accepts(component, NbtTag::from(vec![entry.clone()])))
        .collect();
    components.insert(component, NbtTag::List(entries.into_values().collect()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_item_stack_saved::write_saved;
    use mcrs_minecraft_snbt::{parse_compound, text_form};

    fn picked(
        block: &str,
        properties: &[(&str, &str)],
        entity: Option<&str>,
        copy: DataCopy,
    ) -> Vec<(String, String)> {
        let (blocks, items) = mcrs_minecraft_registry_fixtures::test_corpus();
        let table = mcrs_minecraft_registry_fixtures::test_item_table();
        let registries = mcrs_minecraft_registry_fixtures::test_registries();
        let entry = blocks.block(&format!("minecraft:{block}")).unwrap();
        let state = properties
            .iter()
            .fold(entry.default_state_id, |state, (name, value)| {
                entry.with_text(state, name, value).unwrap()
            });
        let item = items.id_of(&format!("minecraft:{block}")).unwrap();
        let names = PickNames {
            blocks,
            items,
            table: &table,
            registries,
        };
        let entity = entity.map(|snbt| parse_compound(snbt).unwrap());
        let stack = names
            .stack(item, state, entity.as_ref().map(NbtCompound::view), copy)
            .unwrap();
        let lookup = RegistryNames::new(registries, &table);
        let saved = write_saved(stack.as_template(), &lookup).unwrap();
        let mut found: Vec<_> = saved
            .get_compound("components")
            .map(|held| {
                held.iter()
                    .map(|(name, value)| (name.as_str().into_owned(), text_form(value)))
                    .collect()
            })
            .unwrap_or_default();
        found.sort();
        found
    }

    fn expected(snbt: &str) -> Vec<(String, String)> {
        let mut found: Vec<_> = parse_compound(snbt)
            .unwrap()
            .into_iter()
            .map(|(name, value)| (name.into(), text_form(&value)))
            .collect();
        found.sort();
        found
    }

    struct Case {
        name: &'static str,
        block: &'static str,
        properties: &'static [(&'static str, &'static str)],
        entity: Option<&'static str>,
        copy: DataCopy,
        components: &'static str,
    }

    const fn case(
        name: &'static str,
        block: &'static str,
        entity: &'static str,
        components: &'static str,
    ) -> Case {
        Case {
            name,
            block,
            properties: &[],
            entity: Some(entity),
            copy: DataCopy::With,
            components,
        }
    }

    const CASES: &[Case] = &[
        Case {
            properties: &[("level", "7")],
            entity: None,
            copy: DataCopy::Without,
            ..case(
                "light",
                "light",
                "",
                r#"{"minecraft:block_state":{level:"7"}}"#,
            )
        },
        Case {
            copy: DataCopy::Without,
            ..case(
                "chest-no-flag",
                "chest",
                r#"{id:"minecraft:chest",CustomName:"a"}"#,
                "{}",
            )
        },
        case(
            "chest-name-items-kept",
            "chest",
            r#"{id:"minecraft:chest",CustomName:"a",Items:[{Slot:3b,id:"minecraft:dirt",count:2},{Slot:0b,id:"minecraft:stone",count:1}],components:{"minecraft:custom_name":"b","minecraft:lore":["kept"]}}"#,
            r#"{"minecraft:custom_name":"a","minecraft:lore":["kept"],"minecraft:container":[{slot:0,item:{id:"minecraft:stone"}},{slot:3,item:{id:"minecraft:dirt",count:2}}]}"#,
        ),
        case(
            "chest-empty",
            "chest",
            r#"{id:"minecraft:chest",Items:[]}"#,
            "{}",
        ),
        case(
            "copper-chest-empty",
            "copper_chest",
            r#"{id:"minecraft:chest"}"#,
            r#"{"minecraft:container":[]}"#,
        ),
        case(
            "items-unknown-element-dropped",
            "chest",
            r#"{id:"minecraft:chest",Items:[{Slot:0b,id:"minecraft:nothing",count:1},{Slot:1b,id:"minecraft:stone",count:1}]}"#,
            r#"{"minecraft:container":[{slot:1,item:{id:"minecraft:stone"}}]}"#,
        ),
        case(
            "items-slot-of-each-form",
            "chest",
            r#"{id:"minecraft:chest",Items:[{Slot:1.75d,id:"minecraft:dirt",count:2},{id:"minecraft:stone",count:1},{Slot:257,id:"minecraft:stone",count:1},{Slot:2,id:"minecraft:stone",count:1},{Slot:2s,id:"minecraft:dirt",count:3},{Slot:2b,id:"minecraft:nothing",count:1}]}"#,
            r#"{"minecraft:container":[{slot:0,item:{id:"minecraft:stone"}},{slot:1,item:{id:"minecraft:dirt",count:2}},{slot:2,item:{id:"minecraft:dirt",count:3}}]}"#,
        ),
        case(
            "chest-slot-past-the-container",
            "chest",
            r#"{id:"minecraft:chest",Items:[{Slot:26b,id:"minecraft:stone",count:1},{Slot:27b,id:"minecraft:dirt",count:1}]}"#,
            r#"{"minecraft:container":[{slot:26,item:{id:"minecraft:stone"}}]}"#,
        ),
        case(
            "campfire-negative-slot",
            "campfire",
            r#"{id:"minecraft:campfire",Items:[{Slot:3b,id:"minecraft:stone",count:1},{Slot:-1b,id:"minecraft:dirt",count:1}]}"#,
            r#"{"minecraft:container":[{slot:3,item:{id:"minecraft:stone"}}]}"#,
        ),
        case(
            "lock-invalid-name-kept",
            "chest",
            r#"{id:"minecraft:chest",lock:"x",CustomName:"n"}"#,
            r#"{"minecraft:custom_name":"n"}"#,
        ),
        case(
            "lock-empty",
            "beacon",
            r#"{id:"minecraft:beacon",lock:{},Levels:2}"#,
            r#"{"minecraft:block_entity_data":{Levels:2,id:"minecraft:beacon"}}"#,
        ),
        case(
            "furnace-keys-stay",
            "furnace",
            r#"{id:"minecraft:furnace",Items:[{Slot:0b,id:"minecraft:stone",count:1}],lit_time_remaining:5s}"#,
            r#"{"minecraft:block_entity_data":{lit_time_remaining:5s,id:"minecraft:furnace"},"minecraft:container":[{slot:0,item:{id:"minecraft:stone"}}]}"#,
        ),
        case(
            "command-block-state-keys-removed",
            "command_block",
            r#"{id:"minecraft:command_block",CustomName:"c",powered:1b,conditionMet:0b,Command:"x"}"#,
            r#"{"minecraft:block_entity_data":{Command:"x",id:"minecraft:command_block"},"minecraft:custom_name":"c"}"#,
        ),
        case(
            "loot-with-seed",
            "barrel",
            r#"{id:"minecraft:barrel",LootTable:"minecraft:chests/simple_dungeon",LootTableSeed:-1L}"#,
            r#"{"minecraft:container_loot":{loot_table:"minecraft:chests/simple_dungeon",seed:-1L}}"#,
        ),
        case(
            "loot-zero-seed",
            "chest",
            r#"{id:"minecraft:chest",LootTable:"minecraft:chests/simple_dungeon",LootTableSeed:0L}"#,
            r#"{"minecraft:container_loot":{loot_table:"minecraft:chests/simple_dungeon"}}"#,
        ),
        case(
            "pot-loot-stays-in-data",
            "decorated_pot",
            r#"{id:"minecraft:decorated_pot",LootTable:"minecraft:chests/simple_dungeon",LootTableSeed:5L}"#,
            r#"{"minecraft:block_entity_data":{LootTable:"minecraft:chests/simple_dungeon",LootTableSeed:5L,id:"minecraft:decorated_pot"},"minecraft:pot_decorations":{}}"#,
        ),
        case(
            "sign-waxed-back-text",
            "oak_hanging_sign",
            r#"{id:"minecraft:hanging_sign",is_waxed:1b,back_text:{messages:["a","b","c","d"],color:"black",has_glowing_text:0b}}"#,
            r#"{"minecraft:waxed":{},"minecraft:sign_text_back":{messages:["a","b","c","d"],color:"black",has_glowing_text:0b}}"#,
        ),
        case(
            "sign-default-side-unwaxed",
            "oak_sign",
            r#"{id:"minecraft:sign",is_waxed:0b,back_text:{messages:["","","",""],color:"black",has_glowing_text:0b}}"#,
            "{}",
        ),
        case(
            "sign-invalid-side-dropped",
            "oak_sign",
            r#"{id:"minecraft:sign",is_waxed:1b,front_text:"bad"}"#,
            r#"{"minecraft:waxed":{}}"#,
        ),
        case(
            "skull",
            "zombie_head",
            r#"{id:"minecraft:skull",note_block_sound:"minecraft:block.note_block.bell",custom_name:"z"}"#,
            r#"{"minecraft:note_block_sound":"minecraft:block.note_block.bell","minecraft:custom_name":"z"}"#,
        ),
        case(
            "pot-sherds-and-item",
            "decorated_pot",
            r#"{id:"minecraft:decorated_pot",sherds:{front:"minecraft:angler_pottery_sherd",back:"minecraft:brick"},item:{id:"minecraft:dirt",count:1}}"#,
            r#"{"minecraft:pot_decorations":{back:{id:"minecraft:brick"},front:{id:"minecraft:angler_pottery_sherd"}},"minecraft:container":[{slot:0,item:{id:"minecraft:dirt"}}]}"#,
        ),
        Case {
            copy: DataCopy::Without,
            ..case(
                "pot-no-flag-no-sherds",
                "decorated_pot",
                r#"{id:"minecraft:decorated_pot",item:{id:"minecraft:dirt",count:1}}"#,
                r#"{"minecraft:pot_decorations":{}}"#,
            )
        },
        case(
            "banner-layers",
            "red_banner",
            r#"{id:"minecraft:banner",patterns:[{pattern:"minecraft:stripe_top",color:"blue"},{pattern:"minecraft:nothing",color:"white"},{pattern:"minecraft:creeper",color:"white"}]}"#,
            r#"{"minecraft:banner_patterns":[{pattern:"minecraft:stripe_top",color:"blue"},{pattern:"minecraft:creeper",color:"white"}]}"#,
        ),
        Case {
            copy: DataCopy::Without,
            ..case(
                "banner-no-flag",
                "white_banner",
                r#"{id:"minecraft:banner",CustomName:"flag"}"#,
                r#"{"minecraft:custom_name":"flag"}"#,
            )
        },
    ];

    #[test]
    fn pck_blk_005_dat_002_003_005_to_013_the_components_of_a_pick() {
        for case in CASES {
            let found = picked(case.block, case.properties, case.entity, case.copy);
            assert_eq!(found, expected(case.components), "{}", case.name);
        }
    }
}
