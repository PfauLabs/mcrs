use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::UndecodedValue;
use mcrs_minecraft_item_stack::UndecodedWireValue;
use mcrs_minecraft_item_stack_fixtures::ItemTemplateExt;
use mcrs_minecraft_resource::ResourceLocationBuf;

fn template(kind: u16, count: u8) -> ItemTemplate {
    let count = Count::new(count).expect("the test counts are not zero");
    ItemTemplate::new(Kind(kind), count)
}

fn damage_type() -> ComponentType {
    ComponentType(DataComponentType::Damage.id().number())
}

fn damage(value: u8) -> PatchEntry {
    PatchEntry::Value(UndecodedWireValue::new(damage_type(), vec![value]))
}

fn no_damage() -> PatchEntry {
    PatchEntry::Removal(damage_type())
}

fn unknown(path: &str, value: u8) -> PatchEntry {
    PatchEntry::Unknown(UndecodedValue {
        name: ResourceLocationBuf::new("test", path).expect("the test names are valid"),
        bytes: Box::new([value]),
    })
}

#[test]
fn templates_are_equal_when_item_count_and_patch_entries_are_equal() {
    let plain = || template(7, 1);
    let cases: [(&str, ItemTemplate, ItemTemplate, bool); 11] = [
        (
            "the order of a value and an unknown value has no effect",
            plain()
                .with_entry(damage(12))
                .with_entry(unknown("owner", 1)),
            plain()
                .with_entry(unknown("owner", 1))
                .with_entry(damage(12)),
            true,
        ),
        (
            "the order of a removal and an unknown value has no effect",
            plain()
                .with_entry(no_damage())
                .with_entry(unknown("owner", 1)),
            plain()
                .with_entry(unknown("owner", 1))
                .with_entry(no_damage()),
            true,
        ),
        (
            "the order of values and unknown values has no effect",
            plain()
                .with_entry(unknown("owner", 3))
                .with_entry(damage(1))
                .with_entry(unknown("batch", 9)),
            plain()
                .with_entry(unknown("batch", 9))
                .with_entry(unknown("owner", 3))
                .with_entry(damage(1)),
            true,
        ),
        (
            "the last value of a type replaces the earlier one",
            plain().with_entry(damage(1)).with_entry(damage(2)),
            plain().with_entry(damage(2)),
            true,
        ),
        (
            "a removal replaces the value of the type",
            plain().with_entry(damage(1)).with_entry(no_damage()),
            plain().with_entry(no_damage()),
            true,
        ),
        (
            "different values of one type",
            plain().with_entry(damage(1)),
            plain().with_entry(damage(2)),
            false,
        ),
        (
            "different values of one unknown name",
            plain().with_entry(unknown("owner", 1)),
            plain().with_entry(unknown("owner", 2)),
            false,
        ),
        (
            "a removal entry against no entry",
            plain().with_entry(no_damage()),
            plain(),
            false,
        ),
        (
            "a removal entry against a value entry",
            plain().with_entry(no_damage()),
            plain().with_entry(damage(0)),
            false,
        ),
        (
            "different items",
            template(7, 1).with_entry(damage(1)),
            template(8, 1).with_entry(damage(1)),
            false,
        ),
        (
            "different counts",
            template(7, 1).with_entry(damage(1)),
            template(7, 2).with_entry(damage(1)),
            false,
        ),
    ];
    for (name, left, right, equal) in cases {
        assert_eq!(left == right, equal, "{name}");
    }
}
