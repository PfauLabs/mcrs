use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_item_component::BannerPatterns;
use mcrs_minecraft_item_component::Bees;
use mcrs_minecraft_item_component::BundleContents;
use mcrs_minecraft_item_component::ChargedProjectiles;
use mcrs_minecraft_item_component::Container;
use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_component::EnchantmentGlintOverride;
use mcrs_minecraft_item_component::Fireworks;
use mcrs_minecraft_item_component::Food;
use mcrs_minecraft_item_component::Instrument;
use mcrs_minecraft_item_component::InstrumentId;
use mcrs_minecraft_item_component::ItemModel;
use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_component::MapDecorations;
use mcrs_minecraft_item_component::Neutral;
use mcrs_minecraft_item_component::OminousBottleAmplifier;
use mcrs_minecraft_item_component::RegistryValue;
use mcrs_minecraft_item_component::RepairCost;
use mcrs_minecraft_item_component::SuspiciousStewEffects;
use mcrs_minecraft_item_component::Tool;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_equipment::AttributeModifiers;
use mcrs_minecraft_item_equipment::Equippable;
use mcrs_minecraft_item_shape::Entries;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::Values;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_stack::Damage;
use mcrs_minecraft_item_stack::MaxDamage;
use mcrs_minecraft_item_stack::MaxStackSize;
use mcrs_minecraft_item_stack::Prototype;
use mcrs_minecraft_item_stack::Prototypes;
use mcrs_minecraft_item_stack::StackWithTable;
use mcrs_minecraft_item_stack::Unbreakable;
use mcrs_minecraft_item_stack_fixtures::ReportNames;
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_item_table::BakedItems;
use mcrs_minecraft_item_table::DefinitionFile;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::bake;
use mcrs_minecraft_resource::ResourceLocation;

const ITEMS: u16 = 1686;
const ASSETS: &str = concat!(env!("MCRS_WORKSPACE_ROOT"), "/assets/mcrs");

fn names() -> &'static ReportNames {
    report_names().expect("the report names load")
}

struct Corpus {
    baked: BakedItems,
    identifiers: Vec<String>,
}

static CORPUS: LazyLock<Corpus> = LazyLock::new(|| {
    let mut files: Vec<(String, Vec<u8>)> = fs::read_dir(Path::new(ASSETS).join("item_definition"))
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

fn prototypes() -> impl Iterator<Item = &'static Prototype> {
    (0..ITEMS).map(|id| {
        CORPUS
            .baked
            .table
            .prototypes()
            .prototype(Kind(id))
            .expect("each item id below the item count has a prototype")
    })
}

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
    matches!(field(0), Some(ValueView::Leaf(Leaf::Bool(false)))) && is_empty_list(field(1))
}

struct StoredEnchantments<'a>(Entries<'a>);

impl<'a> Typed<'a> for StoredEnchantments<'a> {
    const TYPE: ComponentType = ComponentType(DataComponentType::StoredEnchantments.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        match ValueView::of(value) {
            Ok(ValueView::Entries(entries)) => Some(Self(entries)),
            _ => None,
        }
    }
}

fn has_equippable(view: &StackWithTable<'static, ItemTable>) -> bool {
    let equippable: Option<Equippable> = Holds::get(view);
    equippable.is_some()
}

fn count_held(
    predicate: impl Fn(&Prototype, &StackWithTable<'static, ItemTable>) -> bool,
) -> usize {
    let one = Count::new(1).expect("one is a count");
    prototypes()
        .zip(0..ITEMS)
        .filter(|(prototype, id)| {
            let view = StackWithTable::from_parts(Kind(*id), one, &[], &CORPUS.baked.table);
            predicate(prototype, &view)
        })
        .count()
}

fn count(predicate: impl Fn(&Prototype) -> bool) -> usize {
    prototypes()
        .filter(|prototype| predicate(prototype))
        .count()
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
fn the_prototypes_have_the_counts_of_the_specification() {
    let stack_size =
        |size: i32| count_held(|_, view| held::<MaxStackSize>(view) == Some(MaxStackSize(size)));
    let rarity = |id: i32| count_held(|_, view| rarity_id(view) == Some(id));
    let has_max_damage =
        |view: &StackWithTable<'static, ItemTable>| held::<MaxDamage>(view).is_some();
    let modifiers = |view: &StackWithTable<'static, ItemTable>| {
        held::<AttributeModifiers<'_>>(view).map_or(0, |modifiers| modifiers.iter().count())
    };
    let cases: [(&str, usize, usize); 20] = [
        (
            "STK-SHP-006 max stack size",
            count_held(|_, view| held::<MaxStackSize>(view).is_some()),
            1686,
        ),
        ("STK-SHP-006 size 64", stack_size(64), 1368),
        ("STK-SHP-006 size 1", stack_size(1), 249),
        ("STK-SHP-006 size 16", stack_size(16), 69),
        (
            "STK-SHP-007 max damage",
            count_held(|_, view| has_max_damage(view)),
            84,
        ),
        (
            "STK-SHP-008 damage",
            count_held(|_, view| held::<Damage>(view).is_some()),
            84,
        ),
        (
            "STK-PRO-006 damage 0 and size 1 with max damage",
            count_held(|_, view| {
                has_max_damage(view)
                    && held::<Damage>(view) == Some(Damage(0))
                    && held::<MaxStackSize>(view) == Some(MaxStackSize(1))
            }),
            84,
        ),
        (
            "STK-SHP-009 unbreakable",
            count_held(|_, view| held::<Unbreakable>(view).is_some()),
            0,
        ),
        (
            "STK-SHP-011 item name",
            count_held(|_, view| raw(view, DataComponentType::ItemName).is_some()),
            1686,
        ),
        ("STK-SHP-014 common", rarity(0), 1570),
        ("STK-SHP-014 uncommon", rarity(1), 79),
        ("STK-SHP-014 rare", rarity(2), 18),
        ("STK-SHP-014 epic", rarity(3), 19),
        (
            "STK-SHP-016 no modifier",
            count_held(|_, view| modifiers(view) == 0),
            1593,
        ),
        (
            "STK-SHP-016 1 to 3 modifiers",
            count_held(|_, view| (1..=3).contains(&modifiers(view))),
            93,
        ),
        (
            "STK-SHP-019 food",
            count(|prototype| prototype.get::<Food>().is_some()),
            44,
        ),
        (
            "STK-SHP-019 can always eat",
            count(|prototype| {
                prototype
                    .get::<Food>()
                    .is_some_and(|food| food.can_always_eat)
            }),
            5,
        ),
        (
            "STK-SHP-020 tool",
            count(|prototype| prototype.get::<Tool>().is_some()),
            38,
        ),
        (
            "STK-PRO-002 the maps have no added decoration",
            count(|prototype| {
                prototype
                    .get::<MapDecorations>()
                    .is_some_and(|decorations| decorations.decorations().is_empty())
            }),
            17,
        ),
        (
            "STK-SHP-028 equippable",
            count_held(|_, view| has_equippable(view)),
            84,
        ),
    ];
    for (rule, actual, expected) in cases {
        assert_eq!(actual, expected, "{rule}");
    }
}

#[test]
fn the_prototypes_have_the_flat_values_of_the_specification() {
    let cases: [(&str, usize, usize); 12] = [
        (
            "STK-SHP-037 enchantment glint override",
            count(|prototype| prototype.get() == Some(&EnchantmentGlintOverride(true))),
            7,
        ),
        (
            "STK-SHP-041 potion contents",
            count_held(|_, view| {
                holds_bytes(view, DataComponentType::PotionContents, &[0, 0, 0, 0])
            }),
            4,
        ),
        (
            "STK-SHP-044 suspicious stew effects",
            count(|prototype| prototype.get() == Some(&SuspiciousStewEffects(Vec::new()))),
            1,
        ),
        (
            "STK-SHP-045 ominous bottle amplifier",
            count(|prototype| prototype.get() == Some(&OminousBottleAmplifier(0))),
            1,
        ),
        (
            "STK-SHP-052 charged projectiles",
            count(|prototype| prototype.get() == Some(&ChargedProjectiles(Vec::new()))),
            1,
        ),
        (
            "STK-SHP-051 bundle contents",
            count(|prototype| prototype.get() == Some(&BundleContents(Vec::new()))),
            17,
        ),
        (
            "STK-SHP-058 fireworks",
            count(|prototype| {
                prototype.get::<Fireworks>().is_some_and(|fireworks| {
                    fireworks.flight_duration == 1 && fireworks.explosions.is_empty()
                })
            }),
            1,
        ),
        (
            "STK-SHP-059 banner patterns",
            count(|prototype| prototype.get() == Some(&BannerPatterns(Vec::new()))),
            17,
        ),
        (
            "STK-SHP-053 container",
            count(|prototype| {
                prototype
                    .get::<Container>()
                    .is_some_and(|container| container.slots().is_empty())
            }),
            45,
        ),
        (
            "STK-SHP-056 bees",
            count(|prototype| prototype.get() == Some(&Bees(Vec::new()))),
            2,
        ),
        (
            "STK-SHP-060 stored enchantments",
            count_held(|_, view| {
                held::<StoredEnchantments>(view).is_some_and(|stored| stored.0.len() == 0)
            }),
            1,
        ),
        (
            "STK-SHP-061 painting variant",
            count_held(|_, view| raw(view, DataComponentType::PaintingVariant).is_some()),
            0,
        ),
    ];
    for (rule, actual, expected) in cases {
        assert_eq!(actual, expected, "{rule}");
    }
}

#[test]
fn the_flat_prototypes_name_their_block_state_properties_and_their_instrument() {
    let states = [
        (("copper_golem_pose", "standing"), 8),
        (("honey_level", "0"), 2),
        (("level", "15"), 1),
        (("mode", "start"), 1),
    ];
    for ((name, value), items) in states {
        let expected = [vec![1], text_bytes(name), text_bytes(value)].concat();
        let actual =
            count_held(|_, view| holds_bytes(view, DataComponentType::BlockState, &expected));
        assert_eq!(actual, items, "STK-SHP-038 {name}={value}");
    }

    let ponder = names()
        .id(
            NameTable::Instrument,
            ResourceLocation::new("minecraft", "ponder_goat_horn").expect("a valid name"),
        )
        .expect("the pack has the instrument");
    let horns = count(|prototype| {
        prototype.get::<Instrument>()
            == Some(&Instrument(RegistryValue::Reference(InstrumentId(ponder))))
    });
    assert_eq!(horns, 1, "STK-SHP-046");
}

#[test]
fn each_prototype_has_the_neutral_value_of_each_neutral_type() {
    let one = Count::new(1).expect("one is a count");
    for ((prototype, identifier), id) in prototypes().zip(&CORPUS.identifiers).zip(0..ITEMS) {
        let view = StackWithTable::from_parts(Kind(id), one, &[], &CORPUS.baked.table);
        assert!(rarity_id(&view).is_some(), "STK-SHP-014: {identifier}");
        assert!(
            held::<AttributeModifiers<'_>>(&view).is_some(),
            "STK-SHP-016: {identifier}"
        );
        assert!(
            prototype.get::<RepairCost>() == Some(RepairCost::NEUTRAL),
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
        let model = prototype
            .get::<ItemModel>()
            .map(|model| model.get().to_string());
        assert_eq!(model.as_ref(), Some(identifier), "STK-SHP-012");
    }
}

macro_rules! typed_paths {
    ($($name:ident => $path:literal),* $(,)?) => {
        &[$($path),*]
    };
}

#[test]
fn the_bake_skips_no_type_that_the_item_stack_types() {
    const TYPED: &[&str] = mcrs_minecraft_item_component::for_each_builtin!(typed_paths);
    let typed_but_skipped: Vec<String> = CORPUS
        .baked
        .skipped
        .iter()
        .map(|skipped| skipped.component.to_string())
        .filter(|component| {
            component
                .strip_prefix("minecraft:")
                .is_some_and(|path| TYPED.contains(&path))
        })
        .collect();
    assert_eq!(typed_but_skipped, Vec::<String>::new());
}
