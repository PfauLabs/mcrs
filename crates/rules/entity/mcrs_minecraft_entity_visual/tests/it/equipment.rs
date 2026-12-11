use mcrs_minecraft_entity_visual::Equipment;
use mcrs_minecraft_entity_visual::EquippableAsset;
use mcrs_minecraft_item::component::equippable::EquipmentSlot;
use mcrs_minecraft_item_equipment::Equippable;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::UndecodedWireValue;
use mcrs_minecraft_item_stack_saved::read_saved_bytes;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_registries::WireId;
use mcrs_minecraft_resource::ResourceLocation;

fn wearing(fields: &[(&str, &str)]) -> ItemTemplate {
    let mut saved = NbtCompound::new();
    for (name, value) in fields {
        saved.put(name, NbtTag::String((*value).to_owned()));
    }
    let mut bytes = Vec::new();
    read_saved_bytes(
        Equippable::TYPE,
        &NbtTag::Compound(saved),
        &NoNames,
        &mut bytes,
    )
    .expect("the saved form is an equippable")
    .expect("the equippable type has a shape");
    let mut stack = ItemTemplate::new(Kind(7), Count::ONE);
    stack.put_entry(PatchEntry::Value(UndecodedWireValue::new(
        Equippable::TYPE,
        bytes,
    )));
    stack
}

#[test]
fn the_asset_of_a_worn_stack_comes_from_its_patch_before_its_item() {
    let iron = ResourceLocation::read("minecraft:iron").expect("a name");
    let cases = [
        (
            "a patched asset id",
            Some(wearing(&[("slot", "head"), ("asset_id", "minecraft:iron")])),
            EquippableAsset::Patched(iron),
        ),
        (
            "a patched equippable without an asset id",
            Some(wearing(&[("slot", "head")])),
            EquippableAsset::None,
        ),
        (
            "no patch",
            Some(ItemTemplate::new(Kind(7), Count::ONE)),
            EquippableAsset::ItemDefault(WireId::new(7)),
        ),
        ("an empty slot", None, EquippableAsset::None),
    ];
    for (case, stack, expected) in cases {
        let mut equipment = Equipment::default();
        equipment.set(EquipmentSlot::Head, stack);
        assert_eq!(equipment.asset(EquipmentSlot::Head), expected, "{case}");
    }
}
