use mcrs_minecraft_item::definition::CORPUS_DIRECTORY;
use mcrs_minecraft_item::definition::schema::ItemDefinitionFile;
use mcrs_minecraft_item::{ItemHoverMap, ItemValue};
use mcrs_minecraft_registries::{Named, Registries, Resolve};
use mcrs_minecraft_registry_fixtures::{assets, test_registries};
use mcrs_minecraft_text::{ItemHover, TextMap};
use mcrs_minecraft_worldgen_fixtures::json_files;
use serde_json::{Map, Value, json};

#[derive(serde::Deserialize)]
struct DefaultComponents {
    #[serde(rename = "minecraft:item")]
    item: DefaultItem,
}

#[derive(serde::Deserialize)]
struct DefaultItem {
    components: Map<String, Value>,
}

fn to_hover(set: &Registries, item: &ItemValue) -> ItemHover {
    let named = item.name(set).unwrap();
    TextMap::<ItemValue<Named>, ItemHover>::item(&ItemHoverMap, &named).unwrap()
}

fn to_item(set: &Registries, hover: &ItemHover) -> Result<ItemValue, String> {
    let named = TextMap::<ItemHover, ItemValue<Named>>::item(&ItemHoverMap, hover)
        .map_err(|e| e.to_string())?;
    ItemValue::resolve(named, set).map_err(|e| e.to_string())
}

#[test]
fn every_item_with_its_default_components_survives_the_wire_form() {
    let set = test_registries();
    let files = json_files(&assets().join(CORPUS_DIRECTORY));
    assert!(files.len() > 1000, "{} files", files.len());
    for path in &files {
        let bytes = std::fs::read(path).unwrap();
        let file: ItemDefinitionFile =
            serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let defaults: DefaultComponents =
            serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let item = file.item.description.identifier;
        if item.as_str() == "minecraft:air" {
            continue;
        }
        let mut components = defaults.item.components;
        if !components.contains_key("minecraft:custom_name") {
            components.insert("!minecraft:custom_name".to_owned(), json!({}));
        }
        let raw: ItemHover = serde_json::from_value(
            json!({"id": item.as_str(), "count": 2, "components": components}),
        )
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let resolved = to_item(set, &raw).unwrap_or_else(|e| panic!("{}: {e}", path.display()));

        let hover = to_hover(set, &resolved);
        let decoded = to_item(set, &hover).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(decoded, resolved, "{}", path.display());
        assert_eq!(to_hover(set, &decoded), hover, "{}", path.display());
    }
}

#[test]
fn a_removal_keeps_no_fields_of_its_object() {
    let set = test_registries();
    let hover: ItemHover =
        serde_json::from_str(r#"{"id": "stick", "components": {"!lore": {"ignored": 1}}}"#)
            .unwrap();
    let written: ItemHover =
        serde_json::from_str(r#"{"id": "minecraft:stick", "components": {"!minecraft:lore": {}}}"#)
            .unwrap();
    assert_eq!(to_hover(set, &to_item(set, &hover).unwrap()), written);
}
