use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack_hash::HashScratch;
use mcrs_minecraft_item_stack_hash::hash_stack;
use mcrs_minecraft_item_stack_hash::matches_hashed;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_item_stack_saved::write_saved;
use mcrs_minecraft_item_stack_wire::HashedComponent;
use mcrs_minecraft_item_stack_wire::HashedStack;
use mcrs_minecraft_item_stack_wire::WireStackWithLength;
use mcrs_minecraft_item_stack_wire::WireTemplate;
use mcrs_minecraft_item_stack_wire::read_wire;
use mcrs_minecraft_item_stack_wire::write_wire;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_registry_fixtures::{test_item_table, test_registries};
use mcrs_minecraft_snbt::parse_compound;
use mcrs_minecraft_snbt::write_compound;

use crate::item::harness::hex;

const PATCH_WIRE: &str = "07020110000a03000178000186a00800046e616d6500046d637273000b010800046c696e65060800056e616d656403070414130d";
const PATCH_DELIMITED_WIRE: &str = "070201011000170a03000178000186a00800046e616d6500046d637273000b08010800046c696e6506080800056e616d656403010704001400130d";
const HASHED_WIRE: &str = "060be39a13ec04c574b4c8016971cc99039915c56e06d2ee6d5e0044739cf202130d";
const TEMPLATE_WIRE: &str = "9a080306020110000a03000178000186a00800046e616d6500046d637273000b010800046c696e65060800056e616d6564030704130d";
const PARSED_PATCH_WIRE: &str = "02010110000a03000178000186a00800046e616d6500046d6372730003";
const SWORD_COMPONENTS: &str = r#""minecraft:max_stack_size":16,"minecraft:custom_data":{x:100000,name:"mcrs"},"minecraft:lore":["line"],"minecraft:custom_name":"named","minecraft:damage":7,"minecraft:unbreakable":{},"!minecraft:repair_cost":{},"!minecraft:enchantments":{}"#;

fn names(items: &ItemTable) -> RegistryNames<'_> {
    RegistryNames::new(test_registries(), items)
}

fn saved_sword(count: u8, components: &str, names: &RegistryNames<'_>) -> ItemTemplate {
    let saved = parse_compound(&format!(
        "{{id:\"minecraft:diamond_sword\",count:{count},components:{{{components}}}}}"
    ))
    .unwrap();
    read_saved(&saved, names).unwrap()
}

fn sword() -> VarInt {
    VarInt(i32::from(Item::DiamondSword.id().number()))
}

fn sword_frame(patch: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    VarInt(1).encode(&mut bytes).unwrap();
    sword().encode(&mut bytes).unwrap();
    bytes.extend(hex(patch));
    bytes
}

fn assert_same_saved(read: &ItemTemplate, expected: &ItemTemplate, names: &RegistryNames<'_>) {
    let read = write_saved(read, names).unwrap();
    let expected = write_saved(expected, names).unwrap();
    assert!(
        read.eq_unordered(&expected),
        "read {}, expected {}",
        write_compound(&read),
        write_compound(&expected)
    );
}

fn without_lock(stack: &ItemTemplate) -> (usize, Vec<&PatchEntry>) {
    let lock = ComponentType(DataComponentType::CreativeSlotLock as u16);
    let (locks, rest): (Vec<&PatchEntry>, Vec<&PatchEntry>) = (stack.patch().iter())
        .partition(|entry| matches!(entry, PatchEntry::Value(value) if value.component() == lock));
    (locks.len(), rest)
}

fn delimited(stack: &ItemTemplate, names: &RegistryNames<'_>) -> Vec<u8> {
    WireStackWithLength::write(Some(stack), names, &mut Vec::new())
        .unwrap()
        .bytes()
        .to_vec()
}

fn bare_entry(mut delimited: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    VarInt::decode(&mut delimited)
        .unwrap()
        .encode(&mut out)
        .unwrap();
    VarInt::decode(&mut delimited).unwrap();
    out.extend_from_slice(delimited);
    out
}

fn bare(delimited: &[u8]) -> Vec<u8> {
    let mut input = delimited;
    let mut out = Vec::new();
    let copy = |input: &mut &[u8], out: &mut Vec<u8>| {
        let value = VarInt::decode(input).unwrap();
        value.encode(out).unwrap();
        value.0
    };
    let [_count, _item, values, _removals] = [(); 4].map(|()| copy(&mut input, &mut out));
    for _ in 0..values {
        copy(&mut input, &mut out);
        let length = usize::try_from(VarInt::decode(&mut input).unwrap().0).unwrap();
        out.extend_from_slice(&input[..length]);
        input = &input[length..];
    }
    out.extend_from_slice(input);
    out
}

fn a_patch_matches_the_vanilla_stream_codec() {
    let items = test_item_table();
    let names = names(&items);
    let bytes = sword_frame(PATCH_WIRE);
    let vanilla_delimited = sword_frame(PATCH_DELIMITED_WIRE);
    assert_eq!(bare(&vanilla_delimited), bytes);
    let mut input = bytes.as_slice();
    let read = read_wire(&mut input, &names, &mut Budget::default())
        .unwrap()
        .unwrap();
    assert!(input.is_empty(), "{} bytes are left", input.len());

    let expected = saved_sword(1, SWORD_COMPONENTS, &names);
    let (locks, rest) = without_lock(&read);
    assert_eq!(locks, 1);
    assert_eq!(rest.len(), expected.patch().iter().count());
    assert_same_saved(&read, &expected, &names);

    let mut written = Vec::new();
    write_wire(Some(&read), &names, &mut written).unwrap();
    let ours = delimited(&read, &names);
    assert_eq!(bare(&ours), written);
    assert_eq!(sorted_entries(&ours), sorted_entries(&vanilla_delimited));
}

fn the_length_prefixed_stack_reads_the_vanilla_stream_codec() {
    let items = test_item_table();
    let names = names(&items);
    let bytes = sword_frame(PATCH_DELIMITED_WIRE);
    let mut input = bytes.as_slice();
    let frame = WireStackWithLength::decode(&mut input).unwrap();
    assert!(input.is_empty(), "{} bytes are left", input.len());
    let mut encoded = Vec::new();
    frame.encode(&mut encoded).unwrap();
    assert_eq!(encoded, bytes);

    let read = frame.read(&names, &mut Budget::default()).unwrap().unwrap();
    assert_eq!(without_lock(&read).0, 1);
    assert_same_saved(&read, &saved_sword(1, SWORD_COMPONENTS, &names), &names);

    let mut scratch = Vec::new();
    let written = WireStackWithLength::write(Some(&read), &names, &mut scratch).unwrap();
    assert_eq!(written.read(&names, &mut Budget::default()), Ok(Some(read)));
    assert_eq!(sorted_entries(written.bytes()), sorted_entries(&bytes));
}

fn sorted_entries(frame: &[u8]) -> (Vec<&[u8]>, Vec<i32>) {
    let mut input = frame;
    let mut next = || VarInt::decode(&mut input).unwrap().0;
    let [_count, _item, values, removals] = [next(), next(), next(), next()];
    let mut entries = Vec::new();
    for _ in 0..values {
        let start = input;
        VarInt::decode(&mut input).unwrap();
        let length = usize::try_from(VarInt::decode(&mut input).unwrap().0).unwrap();
        input = &input[length..];
        entries.push(&start[..start.len() - input.len()]);
    }
    entries.sort();
    let mut removed: Vec<i32> = (0..removals)
        .map(|_| VarInt::decode(&mut input).unwrap().0)
        .collect();
    removed.sort_unstable();
    assert!(input.is_empty(), "the frame ends after its removals");
    (entries, removed)
}

fn a_parsed_patch_matches_vanilla_in_the_saved_form_and_on_the_wire() {
    let items = test_item_table();
    let names = names(&items);
    let parsed = saved_sword(
        1,
        r#"max_stack_size:16,custom_data:"{x:100000,name:\"mcrs\"}","!minecraft:damage":{}"#,
        &names,
    );
    let canonical = saved_sword(
        1,
        r#""minecraft:max_stack_size":16,"minecraft:custom_data":{x:100000,name:"mcrs"},"!minecraft:damage":{}"#,
        &names,
    );
    assert_same_saved(&parsed, &canonical, &names);
    let vanilla = sword_frame(PARSED_PATCH_WIRE);
    let read = read_wire(&mut vanilla.as_slice(), &names, &mut Budget::default())
        .unwrap()
        .unwrap();
    assert_same_saved(&read, &canonical, &names);
    let mut written = Vec::new();
    write_wire(Some(&parsed), &names, &mut written).unwrap();
    let ours = delimited(&parsed, &names);
    assert_eq!(bare(&ours), written);
    assert!(same_bare_entries(&vanilla, &ours));
}

fn same_bare_entries(vanilla: &[u8], ours: &[u8]) -> bool {
    let (entries, mut removals) = sorted_entries(ours);
    let mut entries: Vec<Vec<u8>> = entries.into_iter().map(bare_entry).collect();
    let mut input = vanilla;
    let mut next = || VarInt::decode(&mut input).unwrap().0;
    let [_count, _item, values, removed] = [next(), next(), next(), next()];
    if usize::try_from(values).ok() != Some(entries.len()) {
        return false;
    }
    while !entries.is_empty() {
        let Some(found) = entries.iter().position(|entry| input.starts_with(entry)) else {
            return false;
        };
        input = &input[entries.swap_remove(found).len()..];
    }
    let mut vanilla_removals: Vec<i32> = (0..removed)
        .map(|_| VarInt::decode(&mut input).unwrap().0)
        .collect();
    vanilla_removals.sort_unstable();
    removals.sort_unstable();
    input.is_empty() && vanilla_removals == removals
}

fn the_hashed_map_of_a_stack_matches_its_vanilla_wire() {
    let items = test_item_table();
    let names = names(&items);
    let mut scratch = HashScratch::default();
    let stack = saved_sword(1, SWORD_COMPONENTS, &names);
    let hashed = hash_stack(Some(&stack), &names, &mut scratch)
        .unwrap()
        .unwrap();
    let vanilla = HashedStack::decode(&mut &hashed_wire()[..]).unwrap();
    assert_eq!(sorted(&hashed), sorted(&vanilla));
    assert_eq!(
        matches_hashed(Some(&vanilla), Some(&stack), &names, &mut scratch),
        Ok(true)
    );
}

fn hashed_wire() -> Vec<u8> {
    let mut bytes = Vec::new();
    sword().encode(&mut bytes).unwrap();
    VarInt(1).encode(&mut bytes).unwrap();
    bytes.extend(hex(HASHED_WIRE));
    bytes
}

fn sorted(stack: &HashedStack) -> (Vec<(ComponentType, i32)>, Vec<ComponentType>) {
    let mut values: Vec<(ComponentType, i32)> = (stack.values.iter())
        .map(|value| (value.component, value.hash))
        .collect();
    values.sort();
    let mut removals = stack.removals.clone();
    removals.sort();
    (values, removals)
}

fn component(kind: DataComponentType, hash: i32) -> HashedComponent {
    HashedComponent {
        component: ComponentType(kind as u16),
        hash,
    }
}

#[test]
fn the_hashed_map_wire_is_the_vanilla_layout() {
    let bytes = hashed_wire();
    let hashed = HashedStack::decode(&mut &bytes[..]).unwrap();
    let expected = HashedStack {
        kind: Kind(Item::DiamondSword.id().number()),
        count: 1,
        values: vec![
            component(DataComponentType::MaxStackSize, 1769065625),
            component(DataComponentType::CustomData, 1148427506),
            component(DataComponentType::Lore, -476441620),
            component(DataComponentType::CustomName, -756126370),
            component(DataComponentType::Damage, -1726626450),
            component(DataComponentType::Unbreakable, -982207288),
        ],
        removals: vec![
            ComponentType(DataComponentType::RepairCost as u16),
            ComponentType(DataComponentType::Enchantments as u16),
        ],
    };
    assert_eq!(hashed.kind, expected.kind);
    assert_eq!(hashed.count, expected.count);
    assert_eq!(sorted(&hashed), sorted(&expected));
    let mut out = Vec::new();
    hashed.encode(&mut out).unwrap();
    assert_eq!(out, bytes);
}

fn a_template_matches_the_vanilla_stream_codec() {
    let items = test_item_table();
    let names = names(&items);
    let template = saved_sword(3, SWORD_COMPONENTS, &names);
    let mut expected = Vec::new();
    sword().encode(&mut expected).unwrap();
    expected.extend_from_slice(&hex(TEMPLATE_WIRE)[2..]);

    let written = WireTemplate::write(&template, &names).unwrap();
    let mut bare_stack = Vec::new();
    write_wire(Some(&template), &names, &mut bare_stack).unwrap();
    assert_eq!(written.bytes()[..3], expected[..3]);
    assert_eq!(written.bytes()[3..], bare_stack[3..]);
    let lock = [0x14, 0x00];
    let vanilla_frame = sword_frame(PATCH_DELIMITED_WIRE);
    let (mut vanilla, removals) = sorted_entries(&vanilla_frame);
    vanilla.retain(|entry| *entry != lock);
    let ours = delimited(&template, &names);
    assert_eq!(sorted_entries(&ours), (vanilla, removals));
    let decoded = WireTemplate::decode(&mut expected.as_slice()).unwrap();
    assert_same_saved(
        &decoded.read(&names, &mut Budget::default()).unwrap(),
        &template,
        &names,
    );
}

#[test]
fn an_item_stack_reads_and_writes_the_vanilla_wire() {
    a_patch_matches_the_vanilla_stream_codec();
    the_length_prefixed_stack_reads_the_vanilla_stream_codec();
    a_parsed_patch_matches_vanilla_in_the_saved_form_and_on_the_wire();
    the_hashed_map_of_a_stack_matches_its_vanilla_wire();
    a_template_matches_the_vanilla_stream_codec();
}
