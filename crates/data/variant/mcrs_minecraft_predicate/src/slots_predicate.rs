use core::str::FromStr;

use mcrs_minecraft_codec::unique_entries;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape_codec::ItemPredicateFile;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_registries::Registries;
use serde::de::Error as _;
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::entity_view::EntityView;
use crate::predicate_issue::PredicateIssue;
use mcrs_minecraft_item_predicate::BakedItemPredicate;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SlotsPredicate(Vec<SlotPredicate>);

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SlotPredicate {
    name: String,
    range: SlotRange,
    item: ItemPredicateFile,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BakedSlotTest {
    range: SlotRange,
    item: BakedItemPredicate,
}

impl<'de> Deserialize<'de> for SlotsPredicate {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let entries: Vec<(String, ItemPredicateFile)> = unique_entries(d)?;
        let mut slots = Vec::with_capacity(entries.len());
        for (name, item) in entries {
            let range = name.parse().map_err(|UnknownSlotRange| {
                D::Error::custom(format_args!("unknown slot range {name}"))
            })?;
            slots.push(SlotPredicate { name, range, item });
        }
        Ok(SlotsPredicate(slots))
    }
}

impl Serialize for SlotsPredicate {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for slot in &self.0 {
            map.serialize_entry(&slot.name, &slot.item)?;
        }
        map.end()
    }
}

impl SlotsPredicate {
    pub(crate) fn bake<L: NameLookup>(
        &self,
        registries: &Registries,
        names: &L,
    ) -> Result<Box<[BakedSlotTest]>, PredicateIssue> {
        self.0
            .iter()
            .map(|slot| {
                Ok(BakedSlotTest {
                    range: slot.range,
                    item: BakedItemPredicate::read(&slot.item, names, registries)?,
                })
            })
            .collect()
    }
}

impl BakedSlotTest {
    pub(crate) fn matches<W: EntityView>(
        &self,
        world: &W,
        entity: W::Entity,
        items: &ItemTable,
    ) -> bool {
        self.range.any_slot(|slot| {
            world
                .slot(entity, slot)
                .is_some_and(|stack| self.item.matches(stack, items))
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SlotRange {
    Run { first: u16, len: u16 },
    Armor,
}

struct IndexedName {
    prefix: &'static str,
    first: u16,
    count: u16,
}

struct SingleName {
    name: &'static str,
    slot: u16,
}

const INDEXED: [IndexedName; 7] = [
    IndexedName {
        prefix: "container.",
        first: 0,
        count: 54,
    },
    IndexedName {
        prefix: "hotbar.",
        first: 0,
        count: 9,
    },
    IndexedName {
        prefix: "inventory.",
        first: 9,
        count: 27,
    },
    IndexedName {
        prefix: "enderchest.",
        first: 200,
        count: 27,
    },
    IndexedName {
        prefix: "mob.inventory.",
        first: 300,
        count: 8,
    },
    IndexedName {
        prefix: "horse.",
        first: 500,
        count: 15,
    },
    IndexedName {
        prefix: "player.crafting.",
        first: 500,
        count: 4,
    },
];

const SINGLE: [SingleName; 12] = [
    SingleName {
        name: "contents",
        slot: 0,
    },
    SingleName {
        name: "weapon",
        slot: EquipmentSlot::MainHand.number(),
    },
    SingleName {
        name: "weapon.mainhand",
        slot: EquipmentSlot::MainHand.number(),
    },
    SingleName {
        name: "weapon.offhand",
        slot: EquipmentSlot::OffHand.number(),
    },
    SingleName {
        name: "armor.feet",
        slot: EquipmentSlot::Feet.number(),
    },
    SingleName {
        name: "armor.legs",
        slot: EquipmentSlot::Legs.number(),
    },
    SingleName {
        name: "armor.chest",
        slot: EquipmentSlot::Chest.number(),
    },
    SingleName {
        name: "armor.head",
        slot: EquipmentSlot::Head.number(),
    },
    SingleName {
        name: "armor.body",
        slot: EquipmentSlot::Body.number(),
    },
    SingleName {
        name: "saddle",
        slot: EquipmentSlot::Saddle.number(),
    },
    SingleName {
        name: "horse.chest",
        slot: 499,
    },
    SingleName {
        name: "player.cursor",
        slot: 499,
    },
];

const ARMOR: [u16; 5] = [
    EquipmentSlot::Feet.number(),
    EquipmentSlot::Legs.number(),
    EquipmentSlot::Chest.number(),
    EquipmentSlot::Head.number(),
    EquipmentSlot::Body.number(),
];

impl SlotRange {
    fn any_slot(self, test: impl FnMut(u16) -> bool) -> bool {
        match self {
            SlotRange::Run { first, len } => (first..first.saturating_add(len)).any(test),
            SlotRange::Armor => ARMOR.into_iter().any(test),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct UnknownSlotRange;

impl FromStr for SlotRange {
    type Err = UnknownSlotRange;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "weapon.*" => {
                return Ok(SlotRange::Run {
                    first: EquipmentSlot::MainHand.number(),
                    len: 2,
                });
            }
            "armor.*" => return Ok(SlotRange::Armor),
            _ => {}
        }
        if let Some(single) = SINGLE.iter().find(|single| single.name == text) {
            return Ok(SlotRange::Run {
                first: single.slot,
                len: 1,
            });
        }
        for IndexedName {
            prefix,
            first,
            count,
        } in INDEXED
        {
            let Some(index) = text.strip_prefix(prefix) else {
                continue;
            };
            if index == "*" {
                return Ok(SlotRange::Run { first, len: count });
            }
            let canonical = index.bytes().all(|byte| byte.is_ascii_digit())
                && (index == "0" || !index.starts_with('0'));
            if let Ok(index) = index.parse::<u16>()
                && canonical
                && index < count
            {
                return Ok(SlotRange::Run {
                    first: first + index,
                    len: 1,
                });
            }
        }
        Err(UnknownSlotRange)
    }
}
