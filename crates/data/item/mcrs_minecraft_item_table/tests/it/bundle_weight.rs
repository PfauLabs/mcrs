use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::UndecodedWireValue;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_item_table::fits_in_bundle;

use crate::bake::CORPUS;

fn var_int(mut value: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    while value >= 0x80 {
        bytes.push(u8::try_from(value & 0x7f).expect("seven bits") | 0x80);
        value >>= 7;
    }
    bytes.push(u8::try_from(value).expect("seven bits"));
    bytes
}

fn bundle_contents() -> u32 {
    u32::from(DataComponentType::BundleContents.id().number())
}

fn holding(item: Item, count: u8, depth: usize) -> Vec<u8> {
    let mut bytes = var_int(u32::from(item.id().number()));
    bytes.push(count);
    if depth == 0 {
        bytes.extend([0, 0]);
        return bytes;
    }
    bytes.extend([1, 0]);
    bytes.extend(var_int(bundle_contents()));
    bytes.push(1);
    bytes.extend(holding(item, count, depth - 1));
    bytes
}

fn bundle_of_bundles(depth: usize) -> ItemStack {
    let mut template = ItemStack::new(
        Kind(Item::Bundle.id().number()),
        Count::new(1).expect("a count"),
    )
    .into_template();
    let mut bytes = vec![1];
    bytes.extend(holding(Item::Bundle, 99, depth));
    template.put_entry(PatchEntry::Value(UndecodedWireValue::new(
        ComponentType(DataComponentType::BundleContents.id().number()),
        bytes,
    )));
    ItemStack::normalize(template, &CORPUS.baked.table)
}

#[test]
fn bnd_wgt_003_a_stack_fits_in_a_bundle_unless_it_is_empty_a_shulker_box_or_out_of_range() {
    let one =
        |item: Item| ItemStack::new(Kind(item.id().number()), Count::new(1).expect("a count"));
    let cases = [
        ("air", one(Item::Air), false),
        ("shulker box", one(Item::ShulkerBox), false),
        ("red shulker box", one(Item::RedShulkerBox), false),
        ("black shulker box", one(Item::BlackShulkerBox), false),
        ("stone", one(Item::Stone), true),
        ("empty bundle", one(Item::Bundle), true),
        ("chest minecart", one(Item::ChestMinecart), true),
        ("bundle of bundles", bundle_of_bundles(1), true),
        (
            "bundle of bundles out of range",
            bundle_of_bundles(6),
            false,
        ),
    ];
    for (name, stack, fits) in cases {
        let view = StackWithTable::new(&stack, &CORPUS.baked.table);
        assert_eq!(fits_in_bundle(&view), fits, "BND-WGT-003: {name}");
    }
}
