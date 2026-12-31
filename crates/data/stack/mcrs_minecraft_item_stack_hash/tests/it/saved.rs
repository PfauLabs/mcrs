use std::io::Cursor;

use mcrs_minecraft_fixtures::fixture;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::Patch;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::SavedError;
use mcrs_minecraft_item_stack_fixtures::DenseNames as Names;
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_item_stack_saved::read_saved_optional;
use mcrs_minecraft_item_stack_saved::read_saved_patch;
use mcrs_minecraft_item_stack_saved::read_saved_template;
use mcrs_minecraft_item_stack_saved::read_saved_with_slot;
use mcrs_minecraft_item_stack_saved::write_saved;
use mcrs_minecraft_item_stack_saved::write_saved_optional;
use mcrs_minecraft_item_stack_saved::write_saved_with_slot;
use mcrs_minecraft_nbt::nbt_read_helper::NbtReadHelper;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt::write_adaptor::WriteAdaptor;
use mcrs_minecraft_profile::Profile;
use mcrs_minecraft_profile::ProfileIdentity;
use mcrs_minecraft_profile::Property;
use mcrs_minecraft_profile::SkinPatch;
use mcrs_minecraft_snbt::parse_compound;
use mcrs_minecraft_snbt::parse_tag;
use mcrs_minecraft_snbt::write_compound;
use serde::Deserialize;

use crate::common::component;
use crate::common::same_component;
use crate::common::stack;
use crate::common::with_damage;
use crate::common::with_enchantments;
use crate::common::with_saved;
use crate::common::with_saved_named;
use crate::common::with_unbreakable;
use crate::common::without;
use crate::plain_golden::json_of;
use crate::plain_golden::read_json;
use crate::plain_golden::type_of;
use mcrs_minecraft_fixtures::unhex;

const AIR: u16 = 0;
const STONE: u16 = 1;
const DIAMOND_SWORD: u16 = 2;
const SHARPNESS: u16 = 0;
const UNBREAKING: u16 = 1;
const MODIFIERS: &str = r#"[
    {type:"minecraft:attack_damage",id:"minecraft:base_attack_damage",amount:6.0d,operation:"add_value",slot:"mainhand"},
    {type:"minecraft:attack_damage",id:"test:hidden",amount:-2.5d,operation:"add_multiplied_total",display:{type:"hidden"}}]"#;
const TOOL: &str = r##"{rules:[
    {blocks:"#minecraft:mineable/pickaxe",speed:8.0f,correct_for_drops:1b},
    {blocks:["minecraft:stone","minecraft:dirt"]},
    {blocks:"minecraft:dirt",correct_for_drops:0b}],
    default_mining_speed:2.5f,damage_per_block:0,can_destroy_blocks_in_creative:0b}"##;

fn saved(snbt: &str) -> NbtCompound {
    parse_compound(snbt).expect("the test input is valid SNBT")
}

fn with_components(components: &str) -> NbtCompound {
    saved(&format!(
        "{{id:\"minecraft:stone\",components:{{{components}}}}}"
    ))
}

fn assert_same(actual: &NbtCompound, expected: &NbtCompound, case: &str) {
    assert!(
        actual.eq_unordered(expected),
        "{case}: wrote {}, expected {}",
        write_compound(actual),
        write_compound(expected)
    );
}

fn tag_of(bytes: &[u8]) -> NbtTag {
    NbtTag::deserialize(&mut NbtReadHelper::new(Cursor::new(bytes)))
        .expect("the golden holds one NBT value")
}

fn bytes_of(tag: &NbtTag) -> Vec<u8> {
    let mut writer = WriteAdaptor::new(Vec::new());
    tag.serialize(&mut writer)
        .expect("a tag writes to a vector");
    writer.into_inner()
}

#[test]
fn a_saved_stack_with_each_decoded_type_reads_to_its_value_and_writes_back() {
    let nbt = saved(
        r##"{id:"minecraft:diamond_sword",count:2,components:{
            "minecraft:max_stack_size":16,
            "minecraft:max_damage":1561,
            "minecraft:damage":7,
            "minecraft:unbreakable":{},
            "minecraft:item_model":"minecraft:diamond_sword",
            "minecraft:rarity":"epic",
            "minecraft:enchantments":{"minecraft:sharpness":5,"minecraft:unbreaking":255},
            "minecraft:attribute_modifiers":[
                {type:"minecraft:attack_damage",id:"minecraft:base_attack_damage",amount:6.0d,operation:"add_value",slot:"mainhand"},
                {type:"minecraft:attack_damage",id:"test:hidden",amount:-2.5d,operation:"add_multiplied_total",display:{type:"hidden"}}],
            "minecraft:tooltip_display":{hide_tooltip:1b,hidden_components:["minecraft:damage","minecraft:max_stack_size"]},
            "minecraft:repair_cost":3,
            "minecraft:food":{nutrition:4,saturation:1.8000001f,can_always_eat:1b},
            "minecraft:tool":{rules:[
                {blocks:"#minecraft:mineable/pickaxe",speed:8.0f,correct_for_drops:1b},
                {blocks:["minecraft:stone","minecraft:dirt"]},
                {blocks:"minecraft:dirt",correct_for_drops:0b}],
                default_mining_speed:2.5f,damage_per_block:0,can_destroy_blocks_in_creative:0b}
        }}"##,
    );

    let expected = with_unbreakable(with_damage(
        with_saved(
            with_saved(
                stack(DIAMOND_SWORD, 2),
                DataComponentType::MaxStackSize,
                &NbtTag::Int(16),
            ),
            DataComponentType::MaxDamage,
            &NbtTag::Int(1561),
        ),
        7,
    ));
    let expected = with_saved(
        expected,
        DataComponentType::ItemModel,
        &NbtTag::String("minecraft:diamond_sword".into()),
    );
    let expected = with_saved_named(
        expected,
        DataComponentType::Rarity,
        &NbtTag::String("epic".into()),
        &Names,
    );
    let expected = with_saved_named(
        with_enchantments(expected, &[(SHARPNESS, 5), (UNBREAKING, 255)]),
        DataComponentType::AttributeModifiers,
        &parse_tag(MODIFIERS).expect("the test input is valid SNBT"),
        &Names,
    );
    let expected = with_saved_named(
        expected,
        DataComponentType::TooltipDisplay,
        &parse_tag(r#"{hide_tooltip:1b,hidden_components:["minecraft:damage","minecraft:max_stack_size"]}"#)
            .expect("the test input is valid SNBT"),
        &Names,
    );
    let expected = with_saved(expected, DataComponentType::RepairCost, &NbtTag::Int(3));
    let expected = with_saved_named(
        expected,
        DataComponentType::Food,
        &parse_tag("{nutrition:4,saturation:1.8000001f,can_always_eat:1b}")
            .expect("the test input is valid SNBT"),
        &Names,
    );
    let expected = with_saved_named(
        expected,
        DataComponentType::Tool,
        &parse_tag(TOOL).expect("the test input is valid SNBT"),
        &Names,
    );

    assert_eq!(read_saved(&nbt, &Names), Ok(expected.clone()));
    let written = write_saved(&expected, &Names).expect("each value is in range");
    assert_same(&written, &nbt, "each decoded type");
}

#[test]
fn the_writer_gives_the_canonical_form_of_what_the_reader_accepts() {
    let cases: [(&str, &str); 10] = [
        (r#"{id:"stone"}"#, r#"{id:"minecraft:stone",count:1}"#),
        (
            r##"{id:"stone",components:{break_sound:"entity.item.break","minecraft:tool":{rules:[{blocks:"#mineable/pickaxe"}]},entity_data:{id:"zombie"},compostable:{layers:"foo"},cooking_fuel:{burn_time:5.0d,speed_multiplier:-1}}}"##,
            r##"{id:"minecraft:stone",count:1,components:{"minecraft:break_sound":"minecraft:entity.item.break","minecraft:tool":{rules:[{blocks:"#minecraft:mineable/pickaxe"}]},"minecraft:entity_data":{id:"minecraft:zombie"},"minecraft:compostable":{layers:"minecraft:foo"},"minecraft:cooking_fuel":{burn_time:5,speed_multiplier:-1.0f}}}"##,
        ),
        (
            r#"{id:"stone",count:3b,components:{"minecraft:max_stack_size":64.5f,"minecraft:max_damage":10000000000.0d,"minecraft:damage":-0.5d,"minecraft:repair_cost":4294967298L,"minecraft:map_id":2.7d,"minecraft:enchantments":{sharpness:3s},"minecraft:attribute_modifiers":[{type:"attack_damage",id:"base",amount:2,operation:"add_value"}],"minecraft:tooltip_display":{hide_tooltip:2b},"minecraft:food":{nutrition:4.9f,saturation:1,can_always_eat:0.5f},"minecraft:tool":{rules:[{blocks:"stone",speed:2b,correct_for_drops:-1}],default_mining_speed:3L,damage_per_block:2.9d,can_destroy_blocks_in_creative:0L}}}"#,
            r#"{id:"minecraft:stone",count:3,components:{"minecraft:max_stack_size":64,"minecraft:max_damage":2147483647,"minecraft:damage":0,"minecraft:repair_cost":2,"minecraft:map_id":2,"minecraft:enchantments":{"minecraft:sharpness":3},"minecraft:attribute_modifiers":[{type:"minecraft:attack_damage",id:"minecraft:base",amount:2.0d,operation:"add_value"}],"minecraft:tooltip_display":{hide_tooltip:1b},"minecraft:food":{nutrition:4,saturation:1.0f,can_always_eat:1b},"minecraft:tool":{rules:[{blocks:"minecraft:stone",speed:2.0f,correct_for_drops:1b}],default_mining_speed:3.0f,damage_per_block:2,can_destroy_blocks_in_creative:0b}}}"#,
        ),
        (
            r#"{id:"stone",components:{damage:3,"!minecraft:damage":{},"!repair_cost":{},"minecraft:repair_cost":5}}"#,
            r#"{id:"minecraft:stone",count:1,components:{"!minecraft:damage":{},"minecraft:repair_cost":5}}"#,
        ),
        (
            r#"{id:"minecraft:stone",count:5,components:{"minecraft:bundle_contents":[{id:"minecraft:stone"}],"!custom_data":{x:1},repair_cost:2,"!damage":{x:1},"minecraft:custom_name":"named"}}"#,
            r#"{id:"minecraft:stone",count:5,components:{"!minecraft:damage":{},"minecraft:custom_name":"named","minecraft:repair_cost":2,"minecraft:bundle_contents":[{id:"minecraft:stone"}],"!minecraft:custom_data":{}}}"#,
        ),
        (
            r#"{id:"minecraft:stone",count:1,components:{"minecraft:unbreakable":{x:1}}}"#,
            r#"{id:"minecraft:stone",count:1,components:{"minecraft:unbreakable":{}}}"#,
        ),
        (
            r#"{id:"minecraft:stone",count:1,components:{"minecraft:attribute_modifiers":[{type:"attack_damage",id:"base",amount:1.5d,operation:"add_multiplied_base",slot:"any",display:{type:"default"}}],"minecraft:food":{nutrition:0,saturation:0.5f,can_always_eat:0b}}}"#,
            r#"{id:"minecraft:stone",count:1,components:{"minecraft:attribute_modifiers":[{type:"minecraft:attack_damage",id:"minecraft:base",amount:1.5d,operation:"add_multiplied_base"}],"minecraft:food":{nutrition:0,saturation:0.5f}}}"#,
        ),
        (
            r#"{id:"minecraft:stone",count:1,components:{"minecraft:tool":{rules:[{blocks:["stone"]}],default_mining_speed:1.0f,damage_per_block:1,can_destroy_blocks_in_creative:1b},"minecraft:enchantments":{unbreaking:1}}}"#,
            r#"{id:"minecraft:stone",count:1,components:{"minecraft:tool":{rules:[{blocks:"minecraft:stone"}]},"minecraft:enchantments":{"minecraft:unbreaking":1}}}"#,
        ),
        (
            r#"{id:"minecraft:stone",count:1,components:{"minecraft:tooltip_display":{hide_tooltip:0b,hidden_components:["minecraft:damage","damage","max_stack_size"]},"minecraft:item_model":"stone"}}"#,
            r#"{id:"minecraft:stone",count:1,components:{"minecraft:tooltip_display":{hidden_components:["minecraft:damage","minecraft:max_stack_size"]},"minecraft:item_model":"minecraft:stone"}}"#,
        ),
        (
            r#"{id:"minecraft:stone",count:1,components:{"minecraft:attribute_modifiers":[{type:"minecraft:attack_damage",id:"test:shown",amount:1.0d,operation:"add_value",display:{type:"override",value:{text:"shown",bold:1b}}}]}}"#,
            r#"{id:"minecraft:stone",count:1,components:{"minecraft:attribute_modifiers":[{type:"minecraft:attack_damage",id:"test:shown",amount:1.0d,operation:"add_value",display:{type:"override",value:{text:"shown",bold:1b}}}]}}"#,
        ),
    ];
    for (input, canonical) in cases {
        let stack = read_saved(&saved(input), &Names).expect(input);
        let written = write_saved(&stack, &Names).expect(input);
        assert_same(&written, &saved(canonical), input);
    }
}

#[test]
fn an_equippable_takes_its_defaults_and_keeps_an_empty_entity_list_apart_from_no_list() {
    let cases = [
        (
            r#"{slot:"head",dispensable:1b,swappable:1b,damage_on_hurt:1b,equip_on_interact:0b,can_be_sheared:0b}"#,
            r#"{slot:"head"}"#,
        ),
        (r#"{slot:"body"}"#, r#"{slot:"body"}"#),
        (
            r#"{slot:"body",allowed_entities:[]}"#,
            r#"{slot:"body",allowed_entities:[]}"#,
        ),
        (
            r#"{slot:"body",allowed_entities:["pig"]}"#,
            r#"{slot:"body",allowed_entities:"minecraft:pig"}"#,
        ),
        (
            r#"{slot:"feet",shearing_sound:{sound_id:"mcrs:snip",range:"far"}}"#,
            r#"{slot:"feet",shearing_sound:{sound_id:"mcrs:snip"}}"#,
        ),
        (
            r#"{slot:"feet",shearing_sound:{sound_id:"mcrs:snip",range:"x"}}"#,
            r#"{slot:"feet",shearing_sound:{sound_id:"mcrs:snip"}}"#,
        ),
        (
            r#"{slot:"feet",shearing_sound:{sound_id:"mcrs:snip",range:"2.5"}}"#,
            r#"{slot:"feet",shearing_sound:{sound_id:"mcrs:snip"}}"#,
        ),
        (
            r#"{slot:"feet",shearing_sound:{sound_id:"mcrs:snip",range:[1.0d]}}"#,
            r#"{slot:"feet",shearing_sound:{sound_id:"mcrs:snip"}}"#,
        ),
        (
            r#"{slot:"feet",shearing_sound:{sound_id:"mcrs:snip",range:{a:1.0d}}}"#,
            r#"{slot:"feet",shearing_sound:{sound_id:"mcrs:snip"}}"#,
        ),
        (
            r#"{slot:"feet",shearing_sound:{sound_id:"mcrs:snip",range:16.0f}}"#,
            r#"{slot:"feet",shearing_sound:{sound_id:"mcrs:snip",range:16.0f}}"#,
        ),
    ];
    let names = report_names().expect("the report names load");
    let read = |input: &str| {
        read_saved(
            &with_components(&format!(r#""minecraft:equippable":{input}"#)),
            names,
        )
        .expect(input)
    };
    for (input, canonical) in cases {
        let written = write_saved(&read(input), names).expect(input);
        let canonical = saved(&format!(
            r#"{{id:"minecraft:stone",count:1,components:{{"minecraft:equippable":{canonical}}}}}"#
        ));
        assert_same(&written, &canonical, input);
    }
    assert_ne!(
        read(r#"{slot:"body"}"#),
        read(r#"{slot:"body",allowed_entities:[]}"#),
        "STK-SHP-031: no list is not the empty list"
    );
}

#[test]
fn the_patch_keeps_one_order_whatever_the_order_of_the_saved_keys() {
    let forward = with_components(
        r#""minecraft:entity_data":{id:"minecraft:pig"},"!minecraft:block_entity_data":{},"minecraft:repair_cost":2,"!minecraft:damage":{},"minecraft:custom_name":"named""#,
    );
    let backward = with_components(
        r#""minecraft:custom_name":"named","!minecraft:damage":{},"minecraft:repair_cost":2,"!minecraft:block_entity_data":{},"minecraft:entity_data":{id:"minecraft:pig"}"#,
    );

    let stack = read_saved(&forward, &Names).expect("each key is valid");
    assert_eq!(read_saved(&backward, &Names).as_ref(), Ok(&stack));

    let undecoded: Vec<ComponentType> = stack
        .patch()
        .iter()
        .filter_map(|entry| match entry {
            PatchEntry::Value(value) => Some(value.component()),
            _ => None,
        })
        .collect();
    assert_eq!(
        undecoded,
        [
            ComponentType(DataComponentType::CustomName.id().number()),
            ComponentType(DataComponentType::RepairCost.id().number()),
            ComponentType(DataComponentType::EntityData.id().number()),
        ]
    );

    let written = write_saved(&stack, &Names).expect("each entry has a saved form");
    let Some(NbtTag::Compound(patch)) = written.get("components") else {
        panic!("the writer wrote no patch: {}", write_compound(&written));
    };
    let keys: Vec<&str> = patch
        .child_tags
        .iter()
        .map(|(key, _)| key.as_str())
        .collect();
    assert_eq!(
        keys,
        [
            "!minecraft:damage",
            "minecraft:custom_name",
            "minecraft:repair_cost",
            "minecraft:entity_data",
            "!minecraft:block_entity_data",
        ]
    );
}

#[test]
fn the_saved_count_is_an_int_from_1_to_99_and_an_absent_count_is_1() {
    let cases: [(&str, Result<u8, SavedError>); 12] = [
        ("", Ok(1)),
        (",count:1", Ok(1)),
        (",count:99", Ok(99)),
        (",count:0", Err(SavedError::BadCount)),
        (",count:-1", Err(SavedError::BadCount)),
        (",count:100", Err(SavedError::BadCount)),
        (",count:257", Err(SavedError::BadCount)),
        (",count:1b", Ok(1)),
        (",count:64.5f", Ok(64)),
        (",count:4294967298L", Ok(2)),
        (",count:0.5f", Err(SavedError::BadCount)),
        (",count:\"1\"", Err(SavedError::BadCount)),
    ];
    for (count, expected) in cases {
        let nbt = saved(&format!("{{id:\"minecraft:stone\"{count}}}"));
        let read = read_saved(&nbt, &Names).map(|stack| stack.count.get());
        assert_eq!(read, expected, "count `{count}`");
    }

    assert!(write_saved(&stack(STONE, 99), &Names).is_ok());
}

#[test]
fn the_reader_names_the_rule_that_a_saved_stack_breaks() {
    let frames: [(&str, SavedError); 6] = [
        (r"{count:1}", SavedError::BadItemId),
        (r#"{id:"Not An Id"}"#, SavedError::BadItemId),
        (r"{id:7}", SavedError::BadItemId),
        (r#"{id:"minecraft:emerald"}"#, SavedError::UnknownItem),
        (r#"{id:"air"}"#, SavedError::AirItem),
        (r#"{id:"stone",components:[]}"#, SavedError::BadPatch),
    ];
    for (input, expected) in frames {
        assert_eq!(read_saved(&saved(input), &Names), Err(expected), "{input}");
    }

    for (components, expected) in broken_patches() {
        let nbt = with_components(components);
        assert_eq!(read_saved(&nbt, &Names), Err(expected), "{components}");
    }
}

fn broken_patches() -> [(&'static str, SavedError); 25] {
    [
        (r#""Bad Key":1"#, SavedError::BadKey),
        (
            r#""minecraft:creative_slot_lock":{}"#,
            SavedError::WireValueOnly(component(DataComponentType::CreativeSlotLock)),
        ),
        (
            r#""!creative_slot_lock":{}"#,
            SavedError::WireValueOnly(component(DataComponentType::CreativeSlotLock)),
        ),
        (r#""!Bad Key":{}"#, SavedError::BadKey),
        (
            r#""minecraft:no_such_type":1"#,
            SavedError::UnknownComponentType,
        ),
        (
            r#""!minecraft:no_such_type":{}"#,
            SavedError::UnknownComponentType,
        ),
        (r#""!minecraft:damage":1b"#, SavedError::BadRemovalValue),
        (r#"damage:1,"minecraft:damage":2"#, SavedError::RepeatedKey),
        (
            r#""!entity_data":{},"!minecraft:entity_data":{}"#,
            SavedError::RepeatedKey,
        ),
        (
            r#""minecraft:damage":-1.5f"#,
            SavedError::BadShapedValue(component(DataComponentType::Damage)),
        ),
        (
            r#""minecraft:damage":"7""#,
            SavedError::BadShapedValue(component(DataComponentType::Damage)),
        ),
        (
            r#""minecraft:unbreakable":1b"#,
            SavedError::BadShapedValue(component(DataComponentType::Unbreakable)),
        ),
        (
            r#""minecraft:rarity":"legendary""#,
            SavedError::BadShapedValue(component(DataComponentType::Rarity)),
        ),
        (
            r#""minecraft:item_model":"Not An Id""#,
            SavedError::BadShapedValue(component(DataComponentType::ItemModel)),
        ),
        (
            r#""minecraft:food":{nutrition:1}"#,
            SavedError::BadShapedValue(component(DataComponentType::Food)),
        ),
        (
            r#""minecraft:tooltip_display":{hide_tooltip:"true"}"#,
            SavedError::BadShapedValue(component(DataComponentType::TooltipDisplay)),
        ),
        (
            r#""minecraft:attribute_modifiers":[{type:"attack_damage",id:"base",amount:1.0d,operation:"add_value",display:{type:"override"}}]"#,
            SavedError::BadShapedValue(component(DataComponentType::AttributeModifiers)),
        ),
        (
            r#""minecraft:enchantments":{"minecraft:sharpness":0}"#,
            SavedError::BadShapedValue(component(DataComponentType::Enchantments)),
        ),
        (
            r#""minecraft:enchantments":{"minecraft:sharpness":256}"#,
            SavedError::BadShapedValue(component(DataComponentType::Enchantments)),
        ),
        (
            r#""minecraft:food":{nutrition:-1,saturation:0.0f}"#,
            SavedError::BadShapedValue(component(DataComponentType::Food)),
        ),
        (
            r#""minecraft:tool":{rules:[{blocks:"stone",speed:0.0f}]}"#,
            SavedError::BadShapedValue(component(DataComponentType::Tool)),
        ),
        (
            r#""minecraft:enchantments":{"minecraft:mending":1}"#,
            SavedError::BadShapedValue(component(DataComponentType::Enchantments)),
        ),
        (
            r##""minecraft:tool":{rules:[{blocks:"#minecraft:no_such_tag"}]}"##,
            SavedError::BadShapedValue(component(DataComponentType::Tool)),
        ),
        (
            r#""minecraft:tool":{rules:[{blocks:["stone","bedrock"]}]}"#,
            SavedError::BadShapedValue(component(DataComponentType::Tool)),
        ),
        (
            r#""minecraft:tooltip_display":{hidden_components:["minecraft:no_such_type"]}"#,
            SavedError::BadShapedValue(component(DataComponentType::TooltipDisplay)),
        ),
    ]
}

#[test]
fn a_lodestone_target_reads_from_each_array_form_and_a_long_keeps_its_low_32_bits() {
    let read = |pos: &str| {
        read_saved(
            &with_components(&format!(
                r#""minecraft:lodestone_tracker":{{target:{{dimension:"minecraft:overworld",pos:{pos}}}}}"#
            )),
            &Names,
        )
    };
    let cases = [
        ("[I;1,-2,3]", "[I;1,-2,3]"),
        ("[B;1b,-2b,3b]", "[I;1,-2,3]"),
        ("[L;1L,-2L,3L]", "[I;1,-2,3]"),
        ("[L;4294967297L,2147483649L,-1L]", "[I;1,-2147483647,-1]"),
        ("[1,-2,3]", "[I;1,-2,3]"),
    ];
    for (pos, canonical) in cases {
        assert!(read(pos).is_ok(), "{pos}");
        assert_eq!(read(pos), read(canonical), "{pos}");
    }
    assert_eq!(
        read("[1,2]"),
        Err(SavedError::BadShapedValue(component(
            DataComponentType::LodestoneTracker
        )))
    );
}

#[test]
fn a_map_decoration_needs_a_map_with_each_field_and_a_known_type() {
    let cases = [
        r#"{"+":1b}"#,
        r#"{"+":{type:"no_such_type",x:1,z:2,rotation:0}}"#,
    ];
    for decorations in cases {
        let nbt = with_components(&format!(r#""minecraft:map_decorations":{decorations}"#));
        assert_eq!(
            read_saved(&nbt, &Names),
            Err(SavedError::BadShapedValue(component(
                DataComponentType::MapDecorations
            ))),
            "{decorations}"
        );
    }
}

#[test]
fn a_profile_ignores_the_order_of_its_property_groups_but_not_the_case_of_its_name() {
    let profile = |profile: &str| {
        read_saved(
            &with_components(&format!(r#""minecraft:profile":{profile}"#)),
            &Names,
        )
        .expect("the test profile is valid")
    };
    let first_x = profile(r#"{properties:[{name:"x",value:"1"},{name:"y",value:"2"}]}"#);
    let first_y = profile(r#"{properties:[{name:"y",value:"2"},{name:"x",value:"1"}]}"#);
    assert!(same_component(&first_x, &first_y));
    let one_two = profile(r#"{properties:[{name:"x",value:"1"},{name:"x",value:"2"}]}"#);
    let two_one = profile(r#"{properties:[{name:"x",value:"2"},{name:"x",value:"1"}]}"#);
    assert!(!same_component(&one_two, &two_one));
    let upper = profile(r#""Steve""#);
    let lower = profile(r#""steve""#);
    assert!(!same_component(&upper, &lower));
    let partial = |properties: &[(&str, &str)]| Profile {
        profile: ProfileIdentity::Partial {
            name: None,
            id: None,
            properties: properties
                .iter()
                .map(|&(name, value)| Property {
                    name: name.to_owned(),
                    value: value.to_owned(),
                    signature: None,
                })
                .collect(),
        },
        skin: SkinPatch::default(),
    };
    let ungrouped = [
        (
            partial(&[("x", "1"), ("t", "1"), ("x", "1")]),
            partial(&[("x", "1"), ("t", "1"), ("y", "1")]),
            false,
        ),
        (
            partial(&[("x", "1"), ("t", "1"), ("x", "2")]),
            partial(&[("x", "1"), ("x", "2"), ("t", "1")]),
            true,
        ),
    ];
    for (left, right, equal) in ungrouped {
        assert_eq!(left == right, equal, "{left:?} == {right:?}");
        assert_eq!(right == left, equal, "{right:?} == {left:?}");
    }
}

#[test]
fn the_map_form_of_the_properties_holds_at_most_16_properties_in_total() {
    let values = vec![r#""v""#; 17].join(",");
    let nbt = with_components(&format!(
        r#""minecraft:profile":{{properties:{{p:[{values}]}}}}"#
    ));
    assert_eq!(
        read_saved(&nbt, &Names),
        Err(SavedError::BadShapedValue(component(
            DataComponentType::Profile
        )))
    );
}

#[test]
fn the_writer_names_the_rule_that_a_stack_breaks() {
    let unnamed_enchantment = with_enchantments(stack(STONE, 1), &[(9, 1)]);
    let cases: [(ItemTemplate, SavedError); 3] = [
        (stack(999, 1), SavedError::UnnamedId(NameTable::Item)),
        (stack(AIR, 1), SavedError::AirItem),
        (
            unnamed_enchantment,
            SavedError::WireValueOnly(component(DataComponentType::Enchantments)),
        ),
    ];
    for (stack, expected) in cases {
        assert_eq!(write_saved(&stack, &Names), Err(expected), "{stack:?}");
    }
}

#[test]
fn a_template_reads_from_a_map_or_from_one_item_identifier() {
    let cases: [(&str, Result<ItemTemplate, SavedError>); 6] = [
        (r#""minecraft:stone""#, Ok(stack(STONE, 1))),
        (r#""stone""#, Ok(stack(STONE, 1))),
        (r#"{id:"minecraft:stone",count:3}"#, Ok(stack(STONE, 3))),
        (r#""minecraft:air""#, Err(SavedError::AirItem)),
        (
            r#"{id:"minecraft:stone",count:100}"#,
            Err(SavedError::BadCount),
        ),
        ("1", Err(SavedError::BadItemId)),
    ];
    for (input, expected) in cases {
        let tag = parse_tag(input).expect("the test input is valid SNBT");
        assert_eq!(read_saved_template(&tag, &Names), expected, "{input}");
    }
}

fn too_deep_custom_data() -> NbtCompound {
    let mut deep = NbtCompound::new();
    for _ in 0..600 {
        let mut outer = NbtCompound::new();
        outer.put("a", NbtTag::Compound(deep));
        deep = outer;
    }
    let mut patch = NbtCompound::new();
    patch.put("minecraft:custom_data", NbtTag::Compound(deep));
    patch
}

#[test]
fn a_bare_patch_reads_with_the_rules_of_the_patch_of_a_stack() {
    let stone = stack(STONE, 1);
    let cases: [(NbtCompound, Result<Patch, SavedError>); 6] = [
        (
            saved(r#"{"minecraft:damage":3}"#),
            Ok(with_damage(stone.clone(), 3).patch().clone()),
        ),
        (
            saved(r#"{"!minecraft:damage":{}}"#),
            Ok(without(stone.clone(), DataComponentType::Damage)
                .patch()
                .clone()),
        ),
        (
            saved(r#"{"minecraft:damage":1,damage:2}"#),
            Err(SavedError::RepeatedKey),
        ),
        (
            saved(r#"{"test:no_such_type":1}"#),
            Err(SavedError::UnknownComponentType),
        ),
        (
            saved(r#"{"minecraft:damage":-1}"#),
            Err(SavedError::BadShapedValue(component(
                DataComponentType::Damage,
            ))),
        ),
        (too_deep_custom_data(), Err(SavedError::TooDeep)),
    ];
    for (input, expected) in cases {
        assert_eq!(read_saved_patch(&input, &Names), expected, "{input:?}");
    }
}

#[test]
fn the_optional_form_is_an_empty_map_and_the_slot_is_an_unsigned_byte() {
    assert_eq!(read_saved_optional(&NbtCompound::new(), &Names), Ok(None));
    assert_eq!(write_saved_optional(None, &Names), Ok(NbtCompound::new()));
    let stone = stack(STONE, 3);
    let written = write_saved_optional(Some(&stone), &Names).expect("a stone has a saved form");
    assert_eq!(
        read_saved_optional(&written, &Names),
        Ok(Some(stone.clone()))
    );

    let slots: [(&str, Result<u8, SavedError>); 12] = [
        (r#"{id:"stone"}"#, Ok(0)),
        (r#"{id:"stone",Slot:5b}"#, Ok(5)),
        (r#"{id:"stone",Slot:-1b}"#, Ok(255)),
        (r#"{id:"stone",Slot:5}"#, Ok(5)),
        (r#"{id:"stone",Slot:5L}"#, Ok(5)),
        (r#"{id:"stone",Slot:1.75d}"#, Ok(1)),
        (r#"{id:"stone",Slot:-0.5d}"#, Ok(0)),
        (r#"{id:"stone",Slot:-1}"#, Err(SavedError::BadSlot)),
        (r#"{id:"stone",Slot:257}"#, Err(SavedError::BadSlot)),
        (
            r#"{id:"stone",Slot:4294967297.0d}"#,
            Err(SavedError::BadSlot),
        ),
        (r#"{id:"stone",Slot:NaNd}"#, Err(SavedError::BadSlot)),
        (r#"{id:"stone",Slot:"1"}"#, Err(SavedError::BadSlot)),
    ];
    for (input, expected) in slots {
        let read = read_saved_with_slot(&saved(input), &Names).map(|slotted| slotted.slot);
        assert_eq!(read, expected, "{input}");
    }
    let written = write_saved_with_slot(255, &stone, &Names).expect("a stone has a saved form");
    assert_same(
        &written,
        &saved(r#"{id:"minecraft:stone",count:3,Slot:-1b}"#),
        "slot 255",
    );
}

#[derive(Deserialize)]
struct NestedGolden {
    cases: Vec<NestedCase>,
}

#[derive(Deserialize)]
struct NestedCase {
    name: String,
    nbt: String,
}

#[test]
fn a_stack_that_the_game_saved_reads_to_its_value_and_writes_back() {
    let golden: NestedGolden =
        serde_json::from_str(&fixture("item_nested").text()).expect("the golden is JSON");
    let case = golden
        .cases
        .iter()
        .find(|case| case.name == "use_remainder_full")
        .expect("the golden has the case");
    let NbtTag::Compound(nbt) = tag_of(&unhex(&case.nbt)) else {
        panic!("the case is not a map");
    };

    let read = read_saved(&nbt, &Names).expect("the game wrote a valid stack");

    let decoded = without(
        with_saved(
            with_unbreakable(with_damage(
                with_saved(
                    stack(DIAMOND_SWORD, 3),
                    DataComponentType::MaxStackSize,
                    &NbtTag::Int(16),
                ),
                7,
            )),
            DataComponentType::CustomName,
            &NbtTag::String("named".into()),
        ),
        DataComponentType::RepairCost,
    );
    assert_eq!(read, decoded);

    let written = write_saved(&read, &Names).expect("the stack has a saved form");
    assert_same(&written, &nbt, "use_remainder_full");
}

#[derive(Deserialize)]
struct PlainGolden {
    values: Vec<PlainValue>,
    errors: Vec<PlainError>,
}

#[derive(Deserialize)]
struct PlainValue {
    kind: String,
    nbt: Option<String>,
}

#[derive(Deserialize)]
struct PlainError {
    kind: String,
    input: String,
}

const PLAIN_KINDS: [(&str, DataComponentType); 15] = [
    ("repair_cost", DataComponentType::RepairCost),
    (
        "enchantment_glint_override",
        DataComponentType::EnchantmentGlintOverride,
    ),
    ("map_id", DataComponentType::MapId),
    ("profile", DataComponentType::Profile),
    ("map_decorations", DataComponentType::MapDecorations),
    ("lodestone_tracker", DataComponentType::LodestoneTracker),
    ("custom_data", DataComponentType::CustomData),
    (
        "suspicious_stew_effects",
        DataComponentType::SuspiciousStewEffects,
    ),
    (
        "ominous_bottle_amplifier",
        DataComponentType::OminousBottleAmplifier,
    ),
    ("instrument", DataComponentType::Instrument),
    ("dyed_color", DataComponentType::DyedColor),
    ("custom_model_data", DataComponentType::CustomModelData),
    ("block_state", DataComponentType::BlockState),
    ("trim", DataComponentType::Trim),
    ("potion_contents", DataComponentType::PotionContents),
];

fn plain_kind(kind: &str) -> Option<DataComponentType> {
    PLAIN_KINDS
        .iter()
        .find(|(name, _)| *name == kind)
        .map(|(_, component)| *component)
}

const JSON_ONLY_ERRORS: [(&str, &str); 2] = [
    ("enchantment_glint_override", "1"),
    (
        "instrument",
        r#"{"sound_event":"minecraft:entity.item.break","use_duration":-0.0,"range":1.0,"description":"x"}"#,
    ),
];

fn with_component(kind: &str, value: NbtTag) -> NbtCompound {
    let mut patch = NbtCompound::new();
    patch.put(&format!("minecraft:{kind}"), value);
    let mut nbt = saved(r#"{id:"minecraft:stone"}"#);
    nbt.put("components", NbtTag::Compound(patch));
    nbt
}

#[test]
fn the_components_that_the_game_saved_decode_and_write_the_same_bytes() {
    let golden: PlainGolden =
        serde_json::from_str(&fixture("item_plain").text()).expect("the golden is JSON");

    let mut checked = 0;
    for value in &golden.values {
        if plain_kind(&value.kind).is_none() {
            continue;
        }
        let hex = value.nbt.as_ref().expect("each of the nine types is saved");
        let bytes = unhex(hex);
        let nbt = with_component(&value.kind, tag_of(&bytes));
        let read = read_saved(&nbt, &Names).expect("the game wrote a valid component");
        let held = matches!(&read.patch()[..], [PatchEntry::Value(_)]);
        assert!(held, "{} {hex} is not decoded", value.kind);
        let written = write_saved(&read, &Names).expect("the component has a saved form");
        let Some(NbtTag::Compound(patch)) = written.get("components") else {
            panic!("the writer wrote no patch for {}", value.kind);
        };
        let key = format!("minecraft:{}", value.kind);
        let written = patch.get(&key).expect("the writer wrote the component");
        let expected = tag_of(&bytes);
        if matches!(expected, NbtTag::Compound(_) | NbtTag::List(_)) {
            assert!(written.eq_unordered(&expected), "{} {hex}", value.kind);
        } else {
            assert_eq!(bytes_of(written), bytes, "{} {hex}", value.kind);
        }
        checked += 1;
    }
    assert!(checked >= 32, "the golden lost cases: {checked}");

    let mut rejected = 0;
    for error in &golden.errors {
        let Some(component) = plain_kind(&error.kind) else {
            continue;
        };
        if JSON_ONLY_ERRORS.contains(&(error.kind.as_str(), error.input.as_str())) {
            continue;
        }
        let input = parse_tag(&error.input).expect("the rejected input is valid SNBT");
        let nbt = with_component(&error.kind, input);
        assert_eq!(
            read_saved(&nbt, &Names),
            Err(SavedError::BadShapedValue(self::component(component))),
            "{} {}",
            error.kind,
            error.input
        );
        rejected += 1;
    }
    assert!(rejected >= 18, "the golden lost error cases: {rejected}");
}

fn mob_visibility(visibility: f32) -> NbtTag {
    let mut value = NbtCompound::new();
    value.put(
        "targeting_entity_types",
        NbtTag::String("minecraft:zombie".into()),
    );
    value.put("visibility", NbtTag::Float(visibility));
    NbtTag::Compound(value)
}

fn inline_instrument(use_duration: f32) -> NbtTag {
    let mut instrument = NbtCompound::new();
    instrument.put(
        "sound_event",
        NbtTag::String("minecraft:entity.item.break".into()),
    );
    instrument.put("use_duration", NbtTag::Float(use_duration));
    instrument.put("range", NbtTag::Float(1.0));
    instrument.put("description", NbtTag::String("x".into()));
    NbtTag::Compound(instrument)
}

#[test]
fn a_mob_visibility_below_positive_zero_or_not_a_number_is_out_of_range() {
    let nbt = with_component("mob_visibility", mob_visibility(f32::NAN));
    assert!(read_saved(&nbt, &Names).is_err());
    assert!(
        read_json(
            type_of("mob_visibility"),
            r#"{"targeting_entity_types":"minecraft:zombie","visibility":-0.0}"#
        )
        .is_err()
    );
}

#[test]
fn an_inline_instrument_with_a_negative_zero_use_duration_is_out_of_range() {
    assert!(
        read_json(
            type_of("instrument"),
            r#"{"sound_event":"minecraft:entity.item.break","use_duration":-0.0,"range":1.0,"description":"x"}"#
        )
        .is_err()
    );
}

#[test]
fn a_negative_zero_of_nbt_reads_as_positive_zero_from_bytes_and_from_a_tree() {
    type Build = fn(f32) -> NbtTag;
    let cases: [(&str, &str, Build); 2] = [
        ("mob_visibility", "visibility", mob_visibility),
        ("instrument", "use_duration", inline_instrument),
    ];
    for (kind, field, build) in cases {
        let read = |value| read_saved(&with_component(kind, value), &Names);
        let positive = read(build(0.0)).expect("positive zero is in the range");

        let mut bytes = bytes_of(&build(0.0));
        let header = [&[5, 0, field.len() as u8], field.as_bytes()].concat();
        let sign = bytes
            .windows(header.len())
            .position(|window| window == header)
            .expect("the field is a float")
            + header.len();
        bytes[sign] = 0x80;

        assert_eq!(read(tag_of(&bytes)), Ok(positive.clone()), "{kind} bytes");
        assert_eq!(read(build(-0.0)), Ok(positive), "{kind} tree");
    }
}

#[test]
fn a_repeated_json_key_keeps_its_last_value_at_its_first_position() {
    let cases = [
        (
            "enchantments",
            r#"{"sharpness":1,"sharpness":2}"#,
            r#"{"minecraft:sharpness":2}"#,
        ),
        (
            "enchantments",
            r#"{"sharpness":0,"sharpness":2}"#,
            r#"{"minecraft:sharpness":2}"#,
        ),
        (
            "enchantments",
            r#"{"minecraft:sharpness":1,"minecraft:unbreaking":3,"minecraft:sharpness":2}"#,
            r#"{"minecraft:sharpness":2,"minecraft:unbreaking":3}"#,
        ),
        (
            "attack_animation",
            r#"{"duration":1,"duration":3}"#,
            r#"{"duration":3}"#,
        ),
        (
            "attack_animation",
            r#"{"duration":-1,"type":"stab","duration":3}"#,
            r#"{"type":"stab","duration":3}"#,
        ),
        (
            "profile",
            r#"{"name":"Steve","properties":{"x":["1"],"y":["3"],"x":["2"]}}"#,
            r#"{"name":"Steve","properties":[{"name":"x","value":"2"},{"name":"y","value":"3"}]}"#,
        ),
    ];
    for (kind, input, expected) in cases {
        let component = type_of(kind);
        let value = read_json(component, input).unwrap_or_else(|error| panic!("{input}: {error}"));
        assert_eq!(json_of(component, &value), expected, "{input}");
    }
}

#[test]
fn a_json_value_that_does_not_match_its_shape_gives_the_shape_error_at_a_position() {
    let component = type_of("attack_animation");
    let error = read_json(component, "{\"duration\":\"x\",\n\"type\":\"stab\"}")
        .expect_err("a string duration does not match the shape");
    assert!(
        error
            .to_string()
            .starts_with(&ShapeError::BadShape(component).to_string()),
        "{error}"
    );
    assert_eq!(error.line(), 2, "{error}");
}
