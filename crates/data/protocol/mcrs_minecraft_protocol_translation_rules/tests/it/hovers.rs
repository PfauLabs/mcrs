use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_rules::{
    AtlasSubstitute, HoverItem, Hovers, KeySubstitute, ObjectContent, any_uuid,
    int_or_hyphenated_uuid,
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

fn keep(_: &Hovers, _: &mut NbtCompound) -> HoverItem {
    HoverItem::Kept(0)
}

fn remove_components(_: &Hovers, item: &mut NbtCompound) -> HoverItem {
    HoverItem::components(item, |_, components| {
        components.child_tags.clear();
        2
    })
}

fn hovers(item: fn(&Hovers, &mut NbtCompound) -> HoverItem) -> Hovers {
    Hovers {
        keys: &KEYS,
        item,
        uuid: any_uuid,
        atlases: &[AtlasSubstitute {
            atlas: "minecraft:new_atlas",
            substitute: "minecraft:old_atlas",
        }],
        objects: ObjectContent::Keep,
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
            show_item("minecraft:stone", &["minecraft:rarity"]),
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
        assert_eq!(hovers.tree(&mut text), dropped, "{name}");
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
        assert_eq!(hovers(keep).tree(&mut mapped), 0, "{name}");
        assert_eq!(mapped, text, "{name}");
    }
}

#[test]
fn an_entity_hover_that_fails_the_uuid_check_loses_its_hover() {
    let hovers = Hovers {
        uuid: int_or_hyphenated_uuid,
        ..hovers(keep)
    };
    let uuid = |value: NbtTag| {
        hover(
            "show_entity",
            vec![("id", string("minecraft:new_mob")), ("uuid", value)],
        )
    };
    let table = [
        (
            "an int array",
            uuid(NbtTag::IntArray(vec![1, 2, 3, 4])),
            false,
        ),
        (
            "a short int array",
            uuid(NbtTag::IntArray(vec![1, 2])),
            true,
        ),
        (
            "a hyphenated string",
            uuid(string("00000000-0000-0000-0000-000000000001")),
            false,
        ),
        ("a bad string", uuid(string("not a uuid")), true),
        ("no uuid", show_entity("minecraft:new_mob"), true),
    ];
    for (name, mut text, removed) in table {
        let dropped = hovers.tree(&mut text);
        let NbtTag::Compound(text) = text else {
            panic!("{name}: a compound");
        };
        assert_eq!(text.get("hover_event").is_none(), removed, "{name}");
        assert_eq!(dropped, u64::from(removed), "{name}");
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
        hovers(keep).tree(&mut text);
        assert_eq!(text, sprite(expected), "{name}");
    }
}
