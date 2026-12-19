use mcrs_command_reader::{Argument, Reader};
use mcrs_command_syntax::SyntaxError;
use mcrs_minecraft_command::{CommandLevel, Lookup, Source, error_message};
use mcrs_minecraft_command_argument_vanilla::{
    ItemError, ItemInput, ItemLookup, ItemPredicate, ItemPredicateArgument, ItemStackArgument,
};
use mcrs_minecraft_command_registry::RegistryLookup;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_shape::{NameLookup, NameTable};
use mcrs_minecraft_item_stack::{Kind, PatchEntry};
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_registry_fixtures::{test_item_table, test_registries};
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_text::{IntoText, Text};
use std::sync::LazyLock;

struct Items {
    registries: &'static Registries,
    table: ItemTable,
}

impl Items {
    fn registry(&self) -> RegistryLookup<'_> {
        RegistryLookup {
            registries: Some(self.registries),
            ..RegistryLookup::default()
        }
    }
}

impl Lookup for Items {
    fn entries(&self, registry: ResourceLocation<'static>) -> impl Iterator<Item = &str> {
        self.registry().entries(registry)
    }

    fn tags(&self, registry: ResourceLocation<'static>) -> impl Iterator<Item = &str> {
        self.registry().tags(registry)
    }

    fn tag_contains(
        &self,
        registry: ResourceLocation<'static>,
        tag: ResourceLocation<'_>,
        entry: ResourceLocation<'static>,
    ) -> bool {
        self.registry().tag_contains(registry, tag, entry)
    }

    fn player_names(&self) -> impl Iterator<Item = &str> {
        core::iter::empty()
    }

    fn dimensions(&self) -> impl Iterator<Item = &str> {
        core::iter::empty()
    }

    fn tag_entries(
        &self,
        registry: ResourceLocation<'static>,
        tag: ResourceLocation<'_>,
    ) -> impl Iterator<Item = &str> {
        self.registry().tag_entries(registry, tag)
    }
}

impl ItemLookup for Items {
    fn item_names(&self) -> Option<RegistryNames<'_>> {
        Some(RegistryNames::new(self.registries, &self.table))
    }
}

static ITEMS: LazyLock<Items> = LazyLock::new(|| Items {
    registries: test_registries(),
    table: test_item_table(),
});

fn source() -> Source<'static, Items> {
    Source::new(CommandLevel::Gamemasters, &ITEMS)
}

fn parse<'a, A: Argument<Source<'static, Items>>>(
    argument: &A,
    input: &'a str,
) -> (Result<A::Value<'a>, SyntaxError<A::Error>>, usize) {
    let mut reader = Reader::at(input, 0);
    let value = argument.parse(&mut reader, &source());
    (value, reader.cursor())
}

fn stack(input: &str) -> ItemInput {
    match parse(&ItemStackArgument, input) {
        (Ok(item), end) if end == input.len() => item,
        (Ok(_), end) => panic!("{input}: the form ends at {end}"),
        (Err(error), _) => panic!("{input}: {}", text(input, &error)),
    }
}

fn text(input: &str, error: &SyntaxError<ItemError>) -> String {
    format!("{:?}", error_message(input, error))
}

fn key(key: &'static str, with: &[&str]) -> Text {
    Text::translate(
        key,
        with.iter()
            .map(|&text| text.to_owned().into_text())
            .collect::<Vec<Text>>(),
    )
}

fn kind(name: &str) -> Kind {
    let names = ITEMS.item_names().expect("the items are loaded");
    let name = ResourceLocation::read(name).expect("an item name");
    Kind(names.id(NameTable::Item, name).expect("a known item"))
}

fn component(kind: DataComponentType) -> ComponentType {
    ComponentType(kind.id().number())
}

const MALFORMED: [(&str, &str, &[&str], Option<usize>); 22] = [
    ("stone[", "parsing.expected", &["]"], Some(6)),
    ("stone[damage", "parsing.expected", &["="], Some(12)),
    ("stone[damage=1", "parsing.expected", &["]"], Some(14)),
    (
        "stone[damage=1,",
        "arguments.item.component.expected",
        &[],
        Some(15),
    ),
    ("stone[!", "arguments.item.component.expected", &[], Some(7)),
    ("stone[ ", "arguments.item.component.expected", &[], Some(7)),
    (
        "stone[,]",
        "arguments.item.component.unknown",
        &["minecraft:"],
        Some(6),
    ),
    (
        "stone[ ]",
        "arguments.item.component.unknown",
        &["minecraft:"],
        Some(7),
    ),
    (
        "stone[Damage=1]",
        "arguments.item.component.unknown",
        &["minecraft:"],
        Some(6),
    ),
    (
        "stone[!foo:bar]",
        "arguments.item.component.unknown",
        &["foo:bar"],
        Some(7),
    ),
    (
        "stone[creative_slot_lock={}]",
        "arguments.item.component.unknown",
        &["minecraft:creative_slot_lock"],
        Some(6),
    ),
    (
        "stone[!map_post_processing]",
        "arguments.item.component.unknown",
        &["minecraft:map_post_processing"],
        Some(7),
    ),
    (
        "stone[damage=1 damage=2]",
        "parsing.expected",
        &["]"],
        Some(16),
    ),
    ("stone[damageX=1]", "parsing.expected", &["="], Some(12)),
    (
        "stone[damage=1,damage=2]",
        "arguments.item.component.repeated",
        &["minecraft:damage"],
        None,
    ),
    (
        "stone[!damage,damage=1]",
        "arguments.item.component.repeated",
        &["minecraft:damage"],
        None,
    ),
    (
        "stone[!damage,!damage]",
        "arguments.item.component.repeated",
        &["minecraft:damage"],
        None,
    ),
    (
        "stone[damage=1,damage=x]",
        "arguments.item.component.repeated",
        &["minecraft:damage"],
        None,
    ),
    (
        "stone[damage=1,damage",
        "arguments.item.component.repeated",
        &["minecraft:damage"],
        None,
    ),
    (
        "Stone",
        "argument.item.id.invalid",
        &["minecraft:"],
        Some(0),
    ),
    (
        "Minecraft:stone",
        "argument.item.id.invalid",
        &["minecraft:"],
        Some(0),
    ),
    (
        "minecraft:Stone",
        "argument.item.id.invalid",
        &["minecraft:"],
        Some(0),
    ),
];

#[test]
fn a_rare_form_of_the_patch_fails_where_the_client_fails() {
    for (input, message, arguments, position) in MALFORMED {
        let (result, _) = parse(&ItemStackArgument, input);
        let error = result.expect_err(input);
        assert_eq!(
            Some(error_message(input, &error)),
            Some(key(message, arguments)),
            "{input}"
        );
        assert_eq!(error.position, position, "{input}");
    }
}

#[test]
fn a_bad_value_fails_before_it_with_the_type_and_a_snbt_error_keeps_its_position() {
    let cases = [
        ("stone[damage=x,damage=1]", "minecraft:damage", 13),
        ("stone[damage=-1]", "minecraft:damage", 13),
        ("stone[max_stack_size=100]", "minecraft:max_stack_size", 21),
        ("minecraft:air[damage=-1]", "minecraft:damage", 21),
    ];
    for (input, component, position) in cases {
        let error = parse(&ItemStackArgument, input).0.expect_err(input);
        let message = text(input, &error);
        assert!(
            message.contains("arguments.item.component.malformed") && message.contains(component),
            "{input}: {message}"
        );
        assert_eq!(error.position, Some(position), "{input}");
    }
    let error = parse(&ItemStackArgument, "stone[damage=")
        .0
        .expect_err("no value");
    assert_eq!(error.position, Some(13));
    assert!(
        text("stone[damage=", &error).contains("snbt.parser.expected_unquoted_string"),
        "{}",
        text("stone[damage=", &error)
    );
}

#[test]
fn the_form_ends_after_the_item_or_the_bracket() {
    let cases = [
        ("stoneX", 5),
        ("minecraft:stoneX", 15),
        ("stone [damage=1]", 5),
        ("stone[damage=1]x", 15),
        ("stone[damage=1]]", 15),
    ];
    for (input, end) in cases {
        let (result, cursor) = parse(&ItemStackArgument, input);
        assert!(result.is_ok(), "{input}");
        assert_eq!(cursor, end, "{input}");
    }
}

#[test]
fn accepted_forms_give_the_patch_in_normal_form() {
    let damage = |text: &str| stack(text).stack().cloned().expect("not air");
    for same in [
        "stone[damage=1,]",
        "stone[damage=1 , ]",
        "stone[ damage = 1 ]",
    ] {
        assert_eq!(damage(same), damage("stone[damage=1]"), "{same}");
    }
    assert_eq!(damage("stone[]"), damage("stone"));
    let patch = |text: &str| stack(text).stack().expect("not air").patch().to_vec();
    assert!(patch("stone[!food]").is_empty());
    assert!(patch("stone[!damage]").is_empty());
    assert!(patch("stone[max_stack_size=64]").is_empty());
    assert_eq!(
        patch("apple[!food]"),
        [PatchEntry::Removal(component(DataComponentType::Food))]
    );
    let sixteen = patch("apple[max_stack_size=16]");
    assert!(
        matches!(sixteen.as_slice(), [PatchEntry::Value(value)] if value.component() == component(DataComponentType::MaxStackSize)),
        "{sixteen:?}"
    );
    assert_eq!(patch("stone[ damage = 1 , !food ]").len(), 1);
}

#[test]
fn air_reads_its_patch_and_gives_the_empty_stack() {
    for input in [
        "minecraft:air",
        "air[]",
        "minecraft:air[custom_name=\"x\"]",
        "minecraft:air[max_damage=10,max_stack_size=5]",
    ] {
        let item = stack(input);
        assert!(item.stack().is_none(), "{input}");
        assert_eq!(item.kind(), kind("minecraft:air"), "{input}");
    }
    let error = parse(&ItemStackArgument, "minecraft:air[foo=1]")
        .0
        .expect_err("unknown");
    assert_eq!(
        error_message("minecraft:air[foo=1]", &error),
        key("arguments.item.component.unknown", &["minecraft:foo"])
    );
}

#[test]
fn an_item_predicate_reads_any_a_tag_or_an_item_and_fails_after_the_identifier() {
    assert_eq!(parse(&ItemPredicateArgument, "*").0, Ok(ItemPredicate::Any));
    assert_eq!(
        parse(&ItemPredicateArgument, "stone").0,
        Ok(ItemPredicate::Item(kind("minecraft:stone")))
    );
    let (head_armor, _) = parse(&ItemPredicateArgument, "#minecraft:head_armor");
    let head_armor = head_armor.expect("a tag of the item registry");
    assert!(head_armor.test(kind("minecraft:diamond_helmet")));
    assert!(!head_armor.test(kind("minecraft:stone")));
    let cases = [
        (
            "nope 1",
            key("argument.item.id.invalid", &["minecraft:nope"]),
            4,
        ),
        (
            "#nope 1",
            key("arguments.item.tag.unknown", &["minecraft:nope"]),
            5,
        ),
    ];
    for (input, message, position) in cases {
        let error = parse(&ItemPredicateArgument, input).0.expect_err(input);
        assert_eq!(error_message(input, &error), message, "{input}");
        assert_eq!(error.position, Some(position), "{input}");
    }
    let (stone, end) = parse(&ItemPredicateArgument, "stone,1");
    assert!(stone.is_ok());
    assert_eq!(end, 5);
}
