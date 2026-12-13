use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::OpaqueComponent;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::UndecodedWireValue;
use mcrs_minecraft_item_stack_fixtures as fixtures;
use mcrs_minecraft_item_stack_fixtures::GoldenCase;
use mcrs_minecraft_item_stack_fixtures::GoldenSet;
use mcrs_minecraft_item_stack_saved::read_saved_bytes;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_wire::Encode;
use mcrs_minecraft_wire::VarInt;

pub(crate) fn stack(kind: u16, count: u8) -> ItemTemplate {
    let count = Count::new(count).expect("the test counts are not zero");
    ItemTemplate::new(Kind(kind), count)
}

pub(crate) fn same_component(left: &ItemTemplate, right: &ItemTemplate) -> bool {
    let ([PatchEntry::Value(left)], [PatchEntry::Value(right)]) =
        (&**left.patch(), &**right.patch())
    else {
        return false;
    };
    match (
        ValueRef::new(&SHAPES, left.component(), left.bytes()),
        ValueRef::new(&SHAPES, right.component(), right.bytes()),
    ) {
        (Some(left), Some(right)) => ValueView::same(left, right),
        _ => false,
    }
}

pub(crate) fn var_int(value: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    VarInt(i32::try_from(value).expect("the test lengths fit in 32 bits"))
        .encode(&mut bytes)
        .expect("a Vec takes every byte");
    bytes
}

pub(crate) fn unhex(hex: &str) -> Vec<u8> {
    fixtures::unhex(hex).expect("the test holds hex digits")
}

pub(crate) fn golden_cases(set: GoldenSet) -> Vec<GoldenCase> {
    fixtures::golden_cases(set).expect("the golden has every field")
}

pub(crate) fn component(component: DataComponentType) -> ComponentType {
    ComponentType(component.id().number())
}

pub(crate) fn saved_value(component: DataComponentType, saved: &NbtTag) -> Vec<u8> {
    saved_value_named(component, saved, &NoNames)
}

pub(crate) fn saved_value_named(
    component: DataComponentType,
    saved: &NbtTag,
    names: &impl NameLookup,
) -> Vec<u8> {
    let mut bytes = Vec::new();
    read_saved_bytes(self::component(component), saved, names, &mut bytes)
        .expect("the saved form is a value of the type")
        .expect("the type has a shape");
    bytes
}

pub(crate) fn opaque(component: DataComponentType, saved: &NbtTag) -> OpaqueComponent {
    OpaqueComponent {
        type_id: component.id().number(),
        value: saved_value(component, saved),
    }
}

pub(crate) fn with_saved(
    template: ItemTemplate,
    component: DataComponentType,
    saved: &NbtTag,
) -> ItemTemplate {
    with_saved_named(template, component, saved, &NoNames)
}

pub(crate) fn with_saved_named(
    mut template: ItemTemplate,
    component: DataComponentType,
    saved: &NbtTag,
    names: &impl NameLookup,
) -> ItemTemplate {
    template.put_entry(PatchEntry::Value(UndecodedWireValue::new(
        self::component(component),
        saved_value_named(component, saved, names),
    )));
    template
}

pub(crate) fn without(mut template: ItemTemplate, component: DataComponentType) -> ItemTemplate {
    template.put_entry(PatchEntry::Removal(self::component(component)));
    template
}

pub(crate) fn with_damage(template: ItemTemplate, damage: i32) -> ItemTemplate {
    with_saved(template, DataComponentType::Damage, &NbtTag::Int(damage))
}

pub(crate) fn with_unbreakable(template: ItemTemplate) -> ItemTemplate {
    with_saved(
        template,
        DataComponentType::Unbreakable,
        &NbtTag::Compound(NbtCompound::default()),
    )
}

pub(crate) fn with_enchantments(mut template: ItemTemplate, levels: &[(u16, u8)]) -> ItemTemplate {
    let mut bytes = var_int(levels.len());
    for &(enchantment, level) in levels {
        bytes.extend(var_int(usize::from(enchantment)));
        bytes.extend(var_int(usize::from(level)));
    }
    template.put_entry(PatchEntry::Value(UndecodedWireValue::new(
        component(DataComponentType::Enchantments),
        bytes,
    )));
    template
}

pub(crate) fn ensure(holds: bool, failure: impl FnOnce() -> String) -> Result<(), String> {
    if holds { Ok(()) } else { Err(failure()) }
}
