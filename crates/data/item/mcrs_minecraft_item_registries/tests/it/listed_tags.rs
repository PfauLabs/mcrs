use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_item_registries::registry_names::{RegistryNames, SetForm};
use mcrs_minecraft_item_shape_codec::{list_tag_members, write_text};
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack_hash::{HashScratch, hash_stack, matches_hashed};
use mcrs_minecraft_item_stack_saved::{read_saved_template, write_saved};
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt_serde::tag_deserializer::from_tag;
use mcrs_minecraft_registry_fixtures::{tag_members, test_item_table, test_registries};
use mcrs_minecraft_text::Text;

fn stick(component: &str) -> String {
    format!(r#"{{id:"minecraft:stick",count:1,components:{{{component}}}}}"#)
}

fn named(component: &str) -> String {
    stick(&format!(
        r#""minecraft:custom_name":{{text:"x",italic:false,hover_event:{{action:"show_item",id:"minecraft:stick",components:{{{component}}}}}}}"#
    ))
}

fn can_break(blocks: &str) -> String {
    format!(r#""minecraft:can_break":{{blocks:{blocks}}}"#)
}

fn colored(_: &str) -> String {
    r##""minecraft:custom_name":{text:"x",color:"#FF0000",italic:false}"##.to_owned()
}

fn custom_click(blocks: &str) -> String {
    format!(
        r#""minecraft:custom_name":{{text:"x",italic:false,click_event:{{action:"custom",id:"plugin:x",payload:{{id:"plugin:y",components:{{{}}}}}}}}}"#,
        can_break(blocks)
    )
}

fn damage_resistant(types: &str) -> String {
    format!(r#""minecraft:damage_resistant":{{types:{types}}}"#)
}

fn listed(tag: &str) -> String {
    match tag_members::<Block>(test_registries(), tag).as_slice() {
        [only] => format!("\"{only}\""),
        members => format!("[\"{}\"]", members.join("\",\"")),
    }
}

#[test]
fn a_client_without_the_tag_gets_the_members() {
    let items = test_item_table();
    let plain = RegistryNames::new(test_registries(), &items);
    let listing = RegistryNames::new(test_registries(), &items).in_form(SetForm::Members);
    let compound = |snbt: &str| -> NbtCompound {
        mcrs_minecraft_snbt::parse_compound(snbt).unwrap_or_else(|error| panic!("{snbt}: {error}"))
    };
    let read = |snbt: &str| -> ItemTemplate {
        read_saved_template(&NbtTag::Compound(compound(snbt)), &plain)
            .unwrap_or_else(|error| panic!("{snbt}: {error}"))
    };
    let blocks = test_registries()
        .tags::<Block>()
        .expect("the load builds the block tags");
    let one_member = blocks
        .iter()
        .find(|&(tag, _)| blocks.members(tag).count() == 1)
        .map(|(_, name)| name.as_str().to_owned())
        .expect("the vanilla pack has a block tag with one member");

    type Component = fn(&str) -> String;
    let rows: [(Component, String, String); 5] = [
        (
            can_break,
            "\"#minecraft:sand\"".to_owned(),
            listed("minecraft:sand"),
        ),
        (can_break, format!("\"#{one_member}\""), listed(&one_member)),
        (colored, String::new(), String::new()),
        (
            custom_click,
            "\"#minecraft:sand\"".to_owned(),
            "\"#minecraft:sand\"".to_owned(),
        ),
        (
            damage_resistant,
            "\"#minecraft:is_fire\"".to_owned(),
            "\"#minecraft:is_fire\"".to_owned(),
        ),
    ];
    for (component, name, sent) in rows {
        for item in [stick, named] {
            let tagged = read(&item(&component(&name)));
            let expected = read(&item(&component(&sent)));
            let mut bytes = Vec::new();
            let mut wire = |stack, names| {
                WireStack::write_into(Some(stack), names, &mut bytes).expect("the stack encodes")
            };
            assert_eq!(wire(&tagged, &listing), wire(&expected, &plain), "{name}");

            let mut scratch = HashScratch::default();
            let hashed =
                hash_stack(Some(&expected), &plain, &mut scratch).expect("the stack hashes");
            assert!(
                matches_hashed(hashed.as_ref(), Some(&tagged), &listing, &mut scratch)
                    .expect("the tag hashes"),
                "{name}"
            );

            assert_eq!(
                write_saved(&tagged, &plain).expect("the stack saves"),
                compound(&item(&component(&name))),
                "{name}"
            );
        }

        let hover = |set: &str| -> Text {
            from_tag(NbtTag::Compound(compound(&format!(
                r#"{{text:"x",hover_event:{{action:"show_item",id:"minecraft:stick",components:{{{}}}}}}}"#,
                component(set)
            ))))
            .expect("the text reads")
        };
        let (mut listed_text, mut sent_text) = (Vec::new(), Vec::new());
        assert_eq!(
            write_text(&hover(&name), &listing, &mut listed_text).expect("the text encodes"),
            write_text(&hover(&sent), &plain, &mut sent_text).expect("the text encodes"),
            "{name}"
        );

        let chest = |set: &str| {
            compound(&format!(
                "{{id:\"minecraft:chest\",Items:[{}]}}",
                stick(&component(set))
            ))
        };
        let mut client = chest(&name);
        list_tag_members(&mut client, &listing);
        assert_eq!(client, chest(&sent), "{name}");
    }
}
