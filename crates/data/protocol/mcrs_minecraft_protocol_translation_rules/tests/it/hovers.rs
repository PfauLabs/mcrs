use mcrs_minecraft_protocol::PROTOCOL_1_21_4;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_rules::{
    AtlasSubstitute, KeySubstitute, NbtRules, ObjectContent, TextForm,
};

static KEYS: [KeySubstitute; 2] = [
    KeySubstitute {
        key: "minecraft:new_item",
        registry: "minecraft:item",
        substitute: "minecraft:old_item",
    },
    KeySubstitute {
        key: "minecraft:new_mob",
        registry: "minecraft:entity_type",
        substitute: "minecraft:old_mob",
    },
];

fn keep(_: Direction, _: Option<&str>, _: &mut NbtCompound) -> u64 {
    0
}

fn remove_components(_: Direction, _: Option<&str>, components: &mut NbtCompound) -> u64 {
    if components.child_tags.is_empty() {
        return 0;
    }
    components.child_tags.clear();
    2
}

fn hovers(stack: fn(Direction, Option<&str>, &mut NbtCompound) -> u64) -> NbtRules {
    NbtRules {
        layouts: LayoutPair::above(PROTOCOL_1_21_4),
        keys: &KEYS,
        texts: TextForm::Nbt,
        stack: Some(stack),
        conversions: &[],
        fields: &[],
        atlases: &[AtlasSubstitute {
            atlas: "minecraft:new_atlas",
            substitute: "minecraft:old_atlas",
        }],
        objects: ObjectContent::Keep,
        removed_clicks: &[],
        events: None,
        blocks: &[],
        renames: &[],
        key_renames: &[],
    }
}

fn compound(fields: Vec<(&str, NbtTag)>) -> NbtTag {
    let mut compound = NbtCompound::new();
    for (name, value) in fields {
        compound.put(name, value);
    }
    NbtTag::Compound(compound)
}

fn string(value: &str) -> NbtTag {
    NbtTag::String(value.to_string())
}

fn hover(action: &str, fields: Vec<(&str, NbtTag)>) -> NbtTag {
    let mut all = vec![("action", string(action))];
    all.extend(fields);
    compound(vec![("text", string("t")), ("hover_event", compound(all))])
}

fn show_item(id: &str, components: &[&str]) -> NbtTag {
    let components = components
        .iter()
        .map(|key| (*key, compound(vec![])))
        .collect();
    hover(
        "show_item",
        vec![("id", string(id)), ("components", compound(components))],
    )
}

fn show_entity(id: &str) -> NbtTag {
    hover("show_entity", vec![("id", string(id))])
}

fn show_text(inner: NbtTag) -> NbtTag {
    hover("show_text", vec![("value", inner)])
}

#[test]
fn a_hover_maps_its_keys_by_registry_and_counts_what_the_item_hook_removes() {
    let table = [
        (
            "an item key",
            hovers(keep),
            show_item("minecraft:new_item", &[]),
            show_item("minecraft:old_item", &[]),
            0,
        ),
        (
            "an entity key",
            hovers(keep),
            show_entity("minecraft:new_mob"),
            show_entity("minecraft:old_mob"),
            0,
        ),
        (
            "a fallback that is a text",
            hovers(keep),
            compound(vec![
                ("sprite", string("minecraft:x")),
                ("fallback", show_item("minecraft:new_item", &[])),
            ]),
            compound(vec![
                ("sprite", string("minecraft:x")),
                ("fallback", show_item("minecraft:old_item", &[])),
            ]),
            0,
        ),
        (
            "an item key in the entity registry stays",
            hovers(keep),
            show_entity("minecraft:new_item"),
            show_entity("minecraft:new_item"),
            0,
        ),
        (
            "an unlisted key stays",
            hovers(keep),
            show_item("minecraft:stone", &[]),
            show_item("minecraft:stone", &[]),
            0,
        ),
        (
            "components that the hook removes",
            hovers(remove_components),
            show_item("minecraft:stone", &["minecraft:custom_data"]),
            show_item("minecraft:stone", &[]),
            2,
        ),
        (
            "an item with no components counts nothing",
            hovers(remove_components),
            show_item("minecraft:new_item", &[]),
            show_item("minecraft:old_item", &[]),
            0,
        ),
        (
            "a text inside a text hover",
            hovers(keep),
            show_text(show_entity("minecraft:new_mob")),
            show_text(show_entity("minecraft:old_mob")),
            0,
        ),
        (
            "a text in extra",
            hovers(keep),
            compound(vec![(
                "extra",
                NbtTag::List(vec![show_entity("minecraft:new_mob")]),
            )]),
            compound(vec![(
                "extra",
                NbtTag::List(vec![show_entity("minecraft:old_mob")]),
            )]),
            0,
        ),
        (
            "a list of texts",
            hovers(keep),
            NbtTag::List(vec![show_entity("minecraft:new_mob"), string("plain")]),
            NbtTag::List(vec![show_entity("minecraft:old_mob"), string("plain")]),
            0,
        ),
    ];
    for (name, hovers, mut text, expected, dropped) in table {
        assert_eq!(hovers.tree(Direction::Down, &mut text), dropped, "{name}");
        assert_eq!(text, expected, "{name}");
    }
}

#[test]
fn a_text_with_nothing_to_map_stays_as_it_is() {
    let table = [
        ("a plain string", string("hover_event")),
        (
            "a literal that names a key",
            compound(vec![("text", string("minecraft:new_item"))]),
        ),
        (
            "a hover of an unknown action",
            hover("show_other", vec![("id", string("minecraft:new_item"))]),
        ),
        (
            "a hover that is not a compound",
            compound(vec![("hover_event", string("minecraft:new_item"))]),
        ),
        (
            "a list of plain texts",
            NbtTag::List(vec![string("a"), string("b")]),
        ),
    ];
    for (name, text) in table {
        let mut mapped = text.clone();
        assert_eq!(hovers(keep).tree(Direction::Down, &mut mapped), 0, "{name}");
        assert_eq!(mapped, text, "{name}");
    }
}

#[test]
fn an_atlas_of_the_table_takes_its_substitute() {
    let sprite = |atlas: &str| {
        compound(vec![
            ("sprite", string("minecraft:x")),
            ("atlas", string(atlas)),
        ])
    };
    let table = [
        (
            "a named atlas",
            "minecraft:new_atlas",
            "minecraft:old_atlas",
        ),
        ("a bare name", "new_atlas", "minecraft:old_atlas"),
        ("an unlisted atlas", "minecraft:other", "minecraft:other"),
    ];
    for (name, atlas, expected) in table {
        let mut text = sprite(atlas);
        hovers(keep).tree(Direction::Down, &mut text);
        assert_eq!(text, sprite(expected), "{name}");
    }
}
