use core::str::FromStr;

use mcrs_minecraft_codec::unique_entries;
use mcrs_minecraft_item::component::predicate::ItemPredicate;
use mcrs_minecraft_item_stack::NameLookup;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_registries::{Named, Refs, Registries, Resolve, Resolved};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer};

use crate::baked_item_predicate::BakedItemPredicate;
use crate::entity_view::EntityView;
use crate::predicate_issue::PredicateIssue;

#[derive(Clone, Debug, PartialEq, Resolve)]
pub(crate) struct SlotsPredicate<M: Refs = Resolved>(Vec<SlotPredicate<M>>);

#[derive(Clone, Debug, PartialEq, Resolve)]
pub(crate) struct SlotPredicate<M: Refs = Resolved> {
    range: SlotRange,
    item: ItemPredicate<M>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BakedSlotTest {
    range: SlotRange,
    item: BakedItemPredicate,
}

impl<'de> Deserialize<'de> for SlotsPredicate<Named> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let entries: Vec<(String, ItemPredicate<Named>)> = unique_entries(d)?;
        let mut slots = Vec::with_capacity(entries.len());
        for (name, item) in entries {
            let range = name.parse().map_err(|UnknownSlotRange| {
                D::Error::custom(format_args!("unknown slot range {name}"))
            })?;
            slots.push(SlotPredicate { range, item });
        }
        Ok(SlotsPredicate(slots))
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
                    item: BakedItemPredicate::bake(&slot.item, registries, names)?,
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
        slot: 98,
    },
    SingleName {
        name: "weapon.mainhand",
        slot: 98,
    },
    SingleName {
        name: "weapon.offhand",
        slot: 99,
    },
    SingleName {
        name: "armor.feet",
        slot: 100,
    },
    SingleName {
        name: "armor.legs",
        slot: 101,
    },
    SingleName {
        name: "armor.chest",
        slot: 102,
    },
    SingleName {
        name: "armor.head",
        slot: 103,
    },
    SingleName {
        name: "armor.body",
        slot: 105,
    },
    SingleName {
        name: "saddle",
        slot: 106,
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

const ARMOR: [u16; 5] = [100, 101, 102, 103, 105];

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
            "weapon.*" => return Ok(SlotRange::Run { first: 98, len: 2 }),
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
