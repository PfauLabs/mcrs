use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component::UndecodedWireValue;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_table::ItemTable;

pub fn with_wire(
    stack: ItemStack,
    kind: DataComponentType,
    bytes: &[u8],
    table: &ItemTable,
) -> ItemStack {
    let mut template = stack.into_template();
    template.put_entry(PatchEntry::UndecodedWire(UndecodedWireValue::new(
        ComponentType(kind.id().number()),
        None,
        bytes.to_vec(),
    )));
    ItemStack::normalize(template, table)
}

pub fn argb(color: i32) -> [u8; 4] {
    color.to_be_bytes()
}

pub fn text(value: &str) -> Vec<u8> {
    let mut bytes = vec![u8::try_from(value.len()).expect("a short text")];
    bytes.extend(value.as_bytes());
    bytes
}

pub fn var_int(value: u8) -> Vec<u8> {
    if value < 0x80 {
        vec![value]
    } else {
        vec![value | 0x80, 1]
    }
}
