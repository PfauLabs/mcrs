use std::path::{Path, PathBuf};

use mcrs_minecraft_dispatch::BufferedValue;
use mcrs_minecraft_item_predicate::BakedItemPredicate;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_shape::shapes::{ITEM_PREDICATE_ROOT, SHAPES};
use mcrs_minecraft_item_shape_codec::{Saved, SavedSeed};
use mcrs_minecraft_item_stack::{Count, ItemTemplate, Kind};
use mcrs_minecraft_item_stack_saved::{read_saved_patch, read_saved_template, write_saved};
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt_serde::tag_deserializer::TagDeserializer;
use mcrs_minecraft_registry_fixtures::{test_item_table, test_registries};
use serde::Deserialize;
use serde::de::DeserializeSeed;

#[derive(Clone, Copy)]
enum Form {
    Patch,
    ItemPredicate,
    Template,
}

#[derive(Default)]
struct Family {
    files: usize,
    values: usize,
    failures: Vec<String>,
}

fn json_tree(json: &str) -> Result<NbtTag, String> {
    serde_json::from_str(json).map_err(|error| error.to_string())
}

fn as_json(tree: &NbtTag) -> Result<NbtTag, String> {
    json_tree(&serde_json::to_string(tree).map_err(|error| error.to_string())?)
}

fn with_count(template: &NbtTag) -> NbtTag {
    let mut saved = match template {
        NbtTag::String(id) => {
            let mut saved = NbtCompound::new();
            saved.put("id", NbtTag::String(id.clone()));
            saved
        }
        NbtTag::Compound(saved) => saved.clone(),
        other => return other.clone(),
    };
    if saved.get("count").is_none() {
        saved.put("count", NbtTag::Int(1));
    }
    NbtTag::Compound(saved)
}

fn names(items: &ItemTable) -> RegistryNames<'_> {
    RegistryNames::new(test_registries(), items)
}

fn patch_round_trip(source: &NbtTag, items: &ItemTable) -> Result<NbtTag, String> {
    let NbtTag::Compound(saved) = source else {
        return Err("the patch is not an object".to_owned());
    };
    let names = names(items);
    let patch = read_saved_patch(saved, &names).map_err(|error| format!("{error:?}"))?;
    let mut carrier = ItemTemplate::new(
        Kind(
            mcrs_minecraft_item_key::item_keys::Item::Stone
                .id()
                .number(),
        ),
        Count::ONE,
    );
    *carrier.patch_mut() = patch;
    let written = write_saved(&carrier, &names).map_err(|error| format!("{error:?}"))?;
    Ok(written
        .get("components")
        .cloned()
        .unwrap_or_else(|| NbtTag::Compound(NbtCompound::new())))
}

fn predicate_round_trip(source: &NbtTag, items: &ItemTable) -> Result<NbtTag, String> {
    let names = names(items);
    let view =
        BufferedValue::deserialize(TagDeserializer(source)).map_err(|error| error.to_string())?;
    BakedItemPredicate::read(view.view(), &names, test_registries())
        .map_err(|error| format!("{error:?}"))?;
    let mut bytes = Vec::new();
    SavedSeed::at_root(SHAPES, ITEM_PREDICATE_ROOT, &names, &mut bytes)
        .ok_or("the item predicate has a saved seed")?
        .deserialize(TagDeserializer(source))
        .map_err(|error| error.to_string())?;
    let saved = Saved::at_root(SHAPES, ITEM_PREDICATE_ROOT, &bytes, &names)
        .ok_or("the item predicate has a saved form")?;
    json_tree(&serde_json::to_string(&saved).map_err(|error| error.to_string())?)
}

fn template_round_trip(source: &NbtTag, items: &ItemTable) -> Result<NbtTag, String> {
    let names = names(items);
    let template = read_saved_template(source, &names).map_err(|error| format!("{error:?}"))?;
    write_saved(&template, &names)
        .map(NbtTag::Compound)
        .map_err(|error| format!("{error:?}"))
}

impl Family {
    fn check(&mut self, form: Form, file: &Path, at: &str, source: &NbtTag) {
        self.values += 1;
        let file = file
            .strip_prefix(
                mcrs_minecraft_client_jar::vanilla_dir()
                    .expect("the vanilla data pack is installed"),
            )
            .unwrap_or(file)
            .display();
        let items = test_item_table();
        let back = match form {
            Form::Patch => patch_round_trip(source, &items),
            Form::ItemPredicate => predicate_round_trip(source, &items),
            Form::Template => template_round_trip(source, &items),
        };
        let expected = match form {
            Form::Template => with_count(source),
            Form::Patch | Form::ItemPredicate => source.clone(),
        };
        match back.and_then(|back| Ok((as_json(&back)?, as_json(&expected)?))) {
            Ok((back, expected)) if mcrs_minecraft_item_stack_fixtures::same(&back, &expected) => {}
            Ok((back, expected)) => self.failures.push(format!(
                "{file} {at}: re-serialised as {back:?} but the asset has {expected:?}"
            )),
            Err(error) => self.failures.push(format!("{file} {at}: {error}")),
        }
    }

    fn finish(self, name: &str) -> Vec<String> {
        println!(
            "{name}: {} files, {} values, {} failures",
            self.files,
            self.values,
            self.failures.len()
        );
        let mut failures = self.failures;
        if self.files == 0 || self.values == 0 {
            failures.push(format!("{name}: no files or no values"));
        }
        failures
    }
}

fn json_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|ext| ext == "json") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

fn run(name: &str, visit: impl Fn(&mut Family, &Path, &NbtCompound)) -> Vec<String> {
    let mut family = Family::default();
    for file in json_files(
        &mcrs_minecraft_client_jar::vanilla_dir()
            .expect("the vanilla data pack is installed")
            .join(name),
    ) {
        let text = std::fs::read_to_string(&file).unwrap();
        let root = json_tree(&text).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let NbtTag::Compound(root) = root else {
            panic!("{}: the root is not an object", file.display());
        };
        family.files += 1;
        visit(&mut family, &file, &root);
    }
    family.finish(name)
}

fn string<'a>(map: &'a NbtCompound, key: &str) -> Option<&'a str> {
    match map.get(key) {
        Some(NbtTag::String(text)) => Some(text),
        _ => None,
    }
}

fn walk(family: &mut Family, file: &Path, at: &str, value: &NbtTag) {
    let map = match value {
        NbtTag::Compound(map) => map,
        NbtTag::List(items) => {
            for (i, item) in items.iter().enumerate() {
                walk(family, file, &format!("{at}[{i}]"), item);
            }
            return;
        }
        _ => return,
    };
    let field = match string(map, "type") {
        Some("minecraft:set_components") => Some((Form::Patch, "components")),
        Some("minecraft:match_tool") => Some((Form::ItemPredicate, "predicate")),
        Some("minecraft:filtered") => Some((Form::ItemPredicate, "item_filter")),
        _ => None,
    };
    if let Some((form, field)) = field
        && let Some(value) = map.get(field)
    {
        family.check(form, file, &format!("{at}.{field}"), value);
    }
    if map.get("trigger").is_some()
        && let Some(NbtTag::Compound(conditions)) = map.get("conditions")
    {
        for field in ["item", "rod", "fired_from_weapon"] {
            if let Some(predicate) = conditions.get(field) {
                let at = format!("{at}.conditions.{field}");
                family.check(Form::ItemPredicate, file, &at, predicate);
            }
        }
        for field in ["items", "ingredients"] {
            if let Some(NbtTag::List(predicates)) = conditions.get(field) {
                for (i, predicate) in predicates.iter().enumerate() {
                    let at = format!("{at}.conditions.{field}[{i}]");
                    family.check(Form::ItemPredicate, file, &at, predicate);
                }
            }
        }
    }
    for field in ["minecraft:equipment", "minecraft:slots"] {
        if let Some(NbtTag::Compound(slots)) = map.get(field) {
            for (slot, predicate) in &slots.child_tags {
                let at = format!("{at}.{field}.{slot}");
                family.check(Form::ItemPredicate, file, &at, predicate);
            }
        }
    }
    if let Some(NbtTag::Compound(display)) = map.get("display")
        && let Some(icon) = display.get("icon")
    {
        family.check(Form::Template, file, &format!("{at}.display.icon"), icon);
    }
    for (key, child) in &map.child_tags {
        walk(family, file, &format!("{at}.{key}"), child);
    }
}

mod exhaustive {
    use super::*;

    fn recipe_results_are_item_stack_templates() -> Vec<String> {
        run("recipe", |family, file, root| {
            let kind = string(root, "type").unwrap();
            let field = match kind {
                "minecraft:brewing" => "output",
                _ => "result",
            };
            let Some(result) = root.get(field) else {
                return;
            };
            let transmute = matches!(
                kind,
                "minecraft:crafting_transmute" | "minecraft:crafting_special_mapextending"
            );
            if let NbtTag::Compound(result) = result
                && transmute
                && result.get("id").is_none()
            {
                if let Some(components) = result.get("components") {
                    family.check(
                        Form::Patch,
                        file,
                        &format!("{field}.components"),
                        components,
                    );
                }
                return;
            }
            family.check(Form::Template, file, field, result);
        })
    }

    fn loot_table_patches_and_predicates_round_trip() -> Vec<String> {
        run("loot_table", |family, file, root| {
            walk(family, file, "", &NbtTag::Compound(root.clone()));
        })
    }

    fn villager_trades_carry_templates_and_exact_predicates() -> Vec<String> {
        run("villager_trade", |family, file, root| {
            if let Some(gives) = root.get("gives") {
                family.check(Form::Template, file, "gives", gives);
            }
            for field in ["wants", "additional_wants"] {
                if let Some(NbtTag::Compound(cost)) = root.get(field)
                    && let Some(components) = cost.get("components")
                {
                    family.check(
                        Form::Patch,
                        file,
                        &format!("{field}.components"),
                        components,
                    );
                }
            }
            walk(family, file, "", &NbtTag::Compound(root.clone()));
        })
    }

    fn predicate_files_hold_item_predicates() -> Vec<String> {
        run("predicate", |family, file, root| {
            walk(family, file, "", &NbtTag::Compound(root.clone()));
        })
    }

    fn advancement_icons_and_item_predicates_round_trip() -> Vec<String> {
        run("advancement", |family, file, root| {
            walk(family, file, "", &NbtTag::Compound(root.clone()));
        })
    }

    #[test]
    fn every_item_value_of_the_vanilla_pack_round_trips() {
        let failures = [
            recipe_results_are_item_stack_templates(),
            loot_table_patches_and_predicates_round_trip(),
            villager_trades_carry_templates_and_exact_predicates(),
            predicate_files_hold_item_predicates(),
            advancement_icons_and_item_predicates_round_trip(),
        ]
        .concat();
        assert!(
            failures.is_empty(),
            "{} failures\n{}",
            failures.len(),
            failures.join("\n")
        );
    }
}
