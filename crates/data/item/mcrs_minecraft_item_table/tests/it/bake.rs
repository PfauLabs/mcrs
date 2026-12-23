use std::fs;
use std::sync::LazyLock;

use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_equipment::AttributeModifiers;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::Values;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::Prototypes;
use mcrs_minecraft_item_stack_fixtures::ReportNames;
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_item_table::BakedItems;
use mcrs_minecraft_item_table::DefinitionFile;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_item_table::bake;
use mcrs_minecraft_resource::ResourceLocation;

const ITEMS: u16 = 1686;
fn names() -> &'static ReportNames {
    report_names().expect("the report names load")
}

struct Corpus {
    baked: BakedItems,
    identifiers: Vec<String>,
}

static CORPUS: LazyLock<Corpus> = LazyLock::new(|| {
    let mut files: Vec<(String, Vec<u8>)> = fs::read_dir(
        std::fs::canonicalize("../../../..")
            .unwrap()
            .join("assets/mcrs/item_definition"),
    )
    .expect("the item definitions are in the assets")
    .map(|entry| {
        let path = entry.expect("the directory entry is readable").path();
        let bytes = fs::read(&path).expect("the definition is readable");
        (path.display().to_string(), bytes)
    })
    .collect();
    files.sort();
    let baked = bake(
        files
            .iter()
            .map(|(name, bytes)| DefinitionFile { name, bytes }),
        names(),
    )
    .expect("the item definitions bake");
    let identifiers = (0..ITEMS)
        .map(|id| {
            baked
                .table
                .name(NameTable::Item, id)
                .expect("each item id has a name")
                .to_string()
        })
        .collect();
    Corpus { baked, identifiers }
});

fn held<'a, T: Typed<'a>>(view: &'a StackWithTable<'static, ItemTable>) -> Option<T> {
    Holds::get(view)
}

fn raw<'a>(
    view: &'a StackWithTable<'static, ItemTable>,
    component: DataComponentType,
) -> Option<ValueView<'a>> {
    let value = Values::value(view, ComponentType(component.id().number()))?;
    ValueView::of(value).ok()
}

fn holds_bytes(
    view: &StackWithTable<'static, ItemTable>,
    component: DataComponentType,
    expected: &[u8],
) -> bool {
    let component = ComponentType(component.id().number());
    match (
        Values::value(view, component),
        ValueRef::new(&SHAPES, component, expected),
    ) {
        (Some(held), Some(expected)) => ValueView::same(held, expected),
        _ => false,
    }
}

fn text_bytes(text: &str) -> Vec<u8> {
    let length = u8::try_from(text.len()).expect("the test text is short");
    [&[length][..], text.as_bytes()].concat()
}

fn rarity_id(view: &StackWithTable<'static, ItemTable>) -> Option<i32> {
    match raw(view, DataComponentType::Rarity)? {
        ValueView::Leaf(Leaf::Word(word)) => Some(word.id),
        _ => None,
    }
}

fn is_empty_list(view: Option<ValueView<'_>>) -> bool {
    matches!(view, Some(ValueView::Elements(elements)) if elements.len() == 0)
}

fn is_neutral_tooltip_display(view: &StackWithTable<'static, ItemTable>) -> bool {
    let Some(ValueView::Record(record)) = raw(view, DataComponentType::TooltipDisplay) else {
        return false;
    };
    let field = |index: u8| {
        record
            .field(index)
            .ok()
            .and_then(|value| ValueView::of(value).ok())
    };
    matches!(field(0), Some(ValueView::Leaf(Leaf::Bool(true))))
        && matches!(field(1), Some(ValueView::Leaf(Leaf::Bool(false))))
        && is_empty_list(field(2))
}

#[test]
fn the_item_ids_of_the_definitions_are_dense_and_name_each_item() {
    let table = CORPUS.baked.table;
    assert!(
        table.prototype(Kind(ITEMS)).is_none(),
        "STK-SHP-001 counts 1686 items"
    );
    for (id, identifier) in (0..ITEMS).zip(&CORPUS.identifiers) {
        let name = ResourceLocation::read(identifier).expect("an item name is an identifier");
        assert_eq!(table.id(NameTable::Item, name), Some(id), "{identifier}");
    }
    let unknown = ResourceLocation::read("minecraft:no_such_item").expect("an identifier");
    assert_eq!(table.id(NameTable::Item, unknown), None);
    assert_eq!(table.id(NameTable::Block, unknown), None);
}

#[test]
fn each_prototype_has_the_neutral_value_of_each_neutral_type() {
    let one = Count::new(1).expect("one is a count");
    for (identifier, id) in CORPUS.identifiers.iter().zip(0..ITEMS) {
        let view = StackWithTable::from_parts(Kind(id), one, &[], &CORPUS.baked.table);
        assert!(rarity_id(&view).is_some(), "STK-SHP-014: {identifier}");
        assert!(
            held::<AttributeModifiers<'_>>(&view).is_some(),
            "STK-SHP-016: {identifier}"
        );
        assert!(
            matches!(
                raw(&view, DataComponentType::RepairCost),
                Some(ValueView::Leaf(Leaf::Int(0)))
            ),
            "STK-SHP-018: {identifier}"
        );
        assert!(
            is_empty_list(raw(&view, DataComponentType::Lore)),
            "STK-SHP-013: {identifier}"
        );
        assert!(
            held::<Enchantments>(&view).is_some_and(|enchantments| enchantments.is_empty()),
            "STK-SHP-015: {identifier}"
        );
        assert!(
            is_neutral_tooltip_display(&view),
            "STK-SHP-017: {identifier}"
        );
        assert!(
            holds_bytes(&view, DataComponentType::ItemModel, &text_bytes(identifier)),
            "STK-SHP-012: {identifier}"
        );
    }
}
