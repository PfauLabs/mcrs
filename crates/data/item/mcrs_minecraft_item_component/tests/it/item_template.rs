use mcrs_minecraft_item_component::BeeOccupant;
use mcrs_minecraft_item_component::Bees;
use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_component::CustomComponent;
use mcrs_minecraft_item_component::CustomData;
use mcrs_minecraft_item_component::EntityData;
use mcrs_minecraft_item_component::EntityTypeId;
use mcrs_minecraft_item_component::ItemTemplate;
use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_component::Rarity;
use mcrs_minecraft_item_component::RepairCost;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;

#[derive(Clone, PartialEq, Hash)]
struct Owner(u8);

impl CustomComponent for Owner {
    const KEY: &'static str = "test:owner";

    fn encode(&self, bytes: &mut Vec<u8>) {
        bytes.push(self.0);
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        match bytes {
            [owner] => Some(Self(*owner)),
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq, Hash)]
struct Batch(u8);

impl CustomComponent for Batch {
    const KEY: &'static str = "test:batch";

    fn encode(&self, bytes: &mut Vec<u8>) {
        bytes.push(self.0);
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        match bytes {
            [batch] => Some(Self(*batch)),
            _ => None,
        }
    }
}

fn compound(entries: &[(&str, NbtTag)]) -> NbtCompound {
    entries
        .iter()
        .map(|(key, value)| ((*key).to_owned(), value.clone()))
        .collect()
}

fn bee(data: NbtCompound) -> Bees {
    Bees(vec![BeeOccupant {
        entity_data: EntityData::new(EntityTypeId(4), data),
        ticks_in_hive: 0,
        min_ticks_in_hive: 0,
    }])
}

fn template(kind: u16, count: u8) -> ItemTemplate {
    let count = Count::new(count).expect("the test counts are not zero");
    ItemTemplate::new(Kind(kind), count)
}

#[test]
fn templates_are_equal_when_item_count_and_patch_entries_are_equal() {
    let plain = || template(7, 1);
    let one = NbtTag::Int(1);
    let half = NbtTag::Float(0.5);
    let xy = NbtTag::Compound(compound(&[("x", one.clone()), ("y", half.clone())]));
    let yx = NbtTag::Compound(compound(&[("y", half), ("x", one.clone())]));
    let cases: [(&str, ItemTemplate, ItemTemplate, bool); 14] = [
        (
            "the order of two built-in values has no effect",
            plain().set(RepairCost(12)).set(Rarity::Epic),
            plain().set(Rarity::Epic).set(RepairCost(12)),
            true,
        ),
        (
            "the order of a value and a removal has no effect",
            plain().unset::<Rarity>().set(RepairCost(1)),
            plain().set(RepairCost(1)).unset::<Rarity>(),
            true,
        ),
        (
            "the order of built-in and custom values has no effect",
            plain().set(Owner(3)).set(RepairCost(1)).set(Batch(9)),
            plain().set(Batch(9)).set(Owner(3)).set(RepairCost(1)),
            true,
        ),
        (
            "the last value of a type replaces the earlier one",
            plain().set(RepairCost(1)).set(RepairCost(2)),
            plain().set(RepairCost(2)),
            true,
        ),
        (
            "a removal replaces the value of the type",
            plain().set(RepairCost(1)).unset::<RepairCost>(),
            plain().unset::<RepairCost>(),
            true,
        ),
        (
            "the removal of a custom component leaves no entry",
            plain().set(Owner(3)).unset::<Owner>(),
            plain(),
            true,
        ),
        (
            "the key order of custom data has no effect at any depth",
            plain().set(CustomData(compound(&[
                ("a", one.clone()),
                ("b", xy.clone()),
            ]))),
            plain().set(CustomData(compound(&[
                ("b", yx.clone()),
                ("a", one.clone()),
            ]))),
            true,
        ),
        (
            "the key order of bee entity data has no effect at any depth",
            plain().set(bee(compound(&[("a", one.clone()), ("b", xy)]))),
            plain().set(bee(compound(&[("b", yx), ("a", one)]))),
            true,
        ),
        (
            "different values of one type",
            plain().set(RepairCost(1)),
            plain().set(RepairCost(2)),
            false,
        ),
        (
            "different values of one custom type",
            plain().set(Owner(1)),
            plain().set(Owner(2)),
            false,
        ),
        (
            "a removal entry against no entry",
            plain().unset::<RepairCost>(),
            plain(),
            false,
        ),
        (
            "a removal entry against a value entry",
            plain().unset::<RepairCost>(),
            plain().set(RepairCost(0)),
            false,
        ),
        (
            "different items",
            template(7, 1).set(RepairCost(1)),
            template(8, 1).set(RepairCost(1)),
            false,
        ),
        (
            "different counts",
            template(7, 1).set(RepairCost(1)),
            template(7, 2).set(RepairCost(1)),
            false,
        ),
    ];
    for (name, left, right, equal) in cases {
        assert_eq!(left == right, equal, "{name}");
    }
}
