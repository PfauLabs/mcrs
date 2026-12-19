use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_item_table::fits_in_bundle;

use crate::bake::CORPUS;

#[test]
fn bnd_wgt_003_a_stack_fits_in_a_bundle_unless_it_is_empty_or_a_shulker_box() {
    let cases = [
        (Item::Air, false),
        (Item::ShulkerBox, false),
        (Item::RedShulkerBox, false),
        (Item::BlackShulkerBox, false),
        (Item::Stone, true),
        (Item::Bundle, true),
        (Item::ChestMinecart, true),
    ];
    for (item, fits) in cases {
        let stack = ItemStack::new(
            Kind(item.id().number()),
            Count::new(1).expect("one is a count"),
        );
        let view = StackWithTable::new(&stack, &CORPUS.baked.table);
        assert_eq!(fits_in_bundle(&view), fits, "BND-WGT-003: {item:?}");
    }
}
