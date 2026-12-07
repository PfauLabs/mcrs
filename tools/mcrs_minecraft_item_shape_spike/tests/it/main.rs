use std::path::PathBuf;

use mcrs_minecraft_item_shape_spike::names::Names;
use mcrs_minecraft_item_shape_spike::shape::{NodeId, Shapes};
use mcrs_minecraft_item_shape_spike::tree::{self, Format, Tree};
use mcrs_minecraft_item_shape_spike::value::{V, nbt_eq, same, same_in_order, same_maps_free};
use mcrs_minecraft_item_shape_spike::wire::Walk;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_wire::Decode;
use serde_json::{Value as Json, json};

const COLUMNS: [&str; 9] = [
    "bytes", "wire", "json", "nbt", "w2j", "j2w", "n2w", "input", "hash",
];

const INFORMATIONAL: &str = "bytes";

type Cell = Option<Result<(), String>>;

fn load(path: &str) -> Json {
    let full = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    serde_json::from_str(&std::fs::read_to_string(&full).unwrap()).unwrap()
}

fn hex(text: &Json) -> Vec<u8> {
    let text = text.as_str().unwrap();
    (0..text.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&text[index..index + 2], 16).unwrap())
        .collect()
}

fn parse(text: &Json) -> Json {
    let text = text.as_str().unwrap();
    serde_json::from_str(text).unwrap_or_else(|_| Json::String(text.to_owned()))
}

fn registry_order(registries: &Json, registry: &str) -> Vec<String> {
    let mut entries: Vec<(u64, String)> = registries[registry]["entries"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, body)| (body["protocol_id"].as_u64().unwrap(), name.clone()))
        .collect();
    entries.sort();
    entries.into_iter().map(|(_, name)| name).collect()
}

fn check(condition: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if condition { Ok(()) } else { Err(what()) }
}

fn read_all(walk: &Walk, node: NodeId, bytes: &[u8]) -> Result<V, String> {
    let mut rest = bytes;
    let value = walk.read(node, &mut rest)?;
    check(rest.is_empty(), || format!("{} bytes left", rest.len()))?;
    Ok(value)
}

fn write(walk: &Walk, node: NodeId, value: &V) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    walk.write(node, value, &mut bytes)?;
    Ok(bytes)
}

fn same_bytes(walk: &Walk, node: NodeId, value: &V, expected: &[u8]) -> Result<(), String> {
    let bytes = write(walk, node, value)?;
    check(bytes == expected, || {
        format!("wrote {} want {}", to_hex(&bytes), to_hex(expected))
    })
}

fn same_json(walk: &Walk, node: NodeId, value: &V, expected: &Json) -> Result<(), String> {
    let written = walk.write_saved(node, value)?;
    check(tree::json_matches(&written, expected), || {
        format!("wrote {} want {expected}", tree::to_json(&written))
    })
}

fn same_value(left: &V, right: &V) -> Result<(), String> {
    check(same(left, right), || format!("{left:?} != {right:?}"))
}

fn same_through_wire(walk: &Walk, node: NodeId, value: &V, expected: &V) -> Result<(), String> {
    let again = read_all(walk, node, &write(walk, node, value)?)?;
    check(same_in_order(&again, expected), || {
        format!("{again:?} != {expected:?}")
    })
}

fn same_through_wire_maps_free(
    walk: &Walk,
    node: NodeId,
    value: &V,
    expected: &V,
) -> Result<(), String> {
    let again = read_all(walk, node, &write(walk, node, value)?)?;
    check(same_maps_free(&again, expected), || {
        format!("{again:?} != {expected:?}")
    })
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn read_json(walk: &Walk, node: NodeId, text: &Json) -> Result<V, String> {
    let text = text.as_str().unwrap();
    let tree = tree::parse_json(text).unwrap_or_else(|_| Tree::Str(text.to_owned()));
    walk.read_saved(node, &tree, Format::Json)
}

fn sample_cells(walk: &Walk, node: NodeId, sample: &Json) -> Vec<Cell> {
    let wire = hex(&sample["wire"]);
    let from_wire = read_all(walk, node, &wire);
    let on_wire = |run: &dyn Fn(&V) -> Result<(), String>| -> Cell {
        Some(
            from_wire
                .as_ref()
                .map_err(|error| format!("wire read: {error}"))
                .and_then(|value| run(value)),
        )
    };
    let bytes = on_wire(&|value| same_bytes(walk, node, value, &wire));
    let wire_cell = on_wire(&|value| same_through_wire(walk, node, value, value));
    let to_wire = |from: &Result<V, String>| -> Cell {
        Some(from.as_ref().map_err(Clone::clone).and_then(|value| {
            let expected = from_wire
                .as_ref()
                .map_err(|error| format!("wire read: {error}"))?;
            same_through_wire_maps_free(walk, node, value, expected)
        }))
    };
    if let Some(text) = sample.get("value") {
        let input =
            to_wire(&read_json(walk, node, text).map_err(|error| format!("value read: {error}")));
        return vec![bytes, wire_cell, None, None, None, None, None, input, None];
    }
    let json = parse(&sample["json"]);
    let nbt_tag =
        NbtTag::decode(&mut hex(&sample["nbt"]).as_slice()).map_err(|error| format!("{error:?}"));
    let from_nbt = nbt_tag
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|tag| walk.read_saved(node, &tree::from_nbt(tag), Format::Nbt))
        .map_err(|error| format!("nbt read: {error}"));
    let saved_from_nbt = sample.get("saved_source").and_then(Json::as_str) == Some("nbt");
    let from_json = if saved_from_nbt {
        from_nbt.clone()
    } else {
        read_json(walk, node, &sample["json"]).map_err(|error| format!("json read: {error}"))
    };
    let json_cell = from_json
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|value| same_json(walk, node, value, &json));
    let nbt_cell = from_nbt.as_ref().map_err(Clone::clone).and_then(|value| {
        let written = tree::to_nbt(&walk.write_saved(node, value)?);
        let expected = nbt_tag.as_ref().map_err(Clone::clone)?;
        check(nbt_eq(&written, expected), || {
            format!("wrote {written:?} want {expected:?}")
        })
    });
    let input = Some(
        read_json(walk, node, &sample["input"])
            .map_err(|error| format!("input read: {error}"))
            .and_then(|value| {
                let expected = from_wire
                    .as_ref()
                    .map_err(|error| format!("wire read: {error}"))?;
                same_through_wire(walk, node, &value, expected)
            }),
    );
    let read_source = sample.get("wire_source").and_then(Json::as_str) == Some("read");
    let hash = sample.get("hash").and_then(|_| {
        on_wire(&|value| {
            let found = tree::hash(&walk.write_saved(node, value)?) as i32;
            check(Some(i64::from(found)) == sample["hash"].as_i64(), || {
                format!("hash {found} want {}", sample["hash"])
            })
        })
    });
    let after_wire = |cell: Cell| if read_source { None } else { cell };
    vec![
        bytes,
        wire_cell,
        Some(json_cell),
        Some(nbt_cell),
        on_wire(&|value| same_json(walk, node, value, &json)),
        after_wire(if saved_from_nbt {
            None
        } else {
            to_wire(&from_json)
        }),
        after_wire(to_wire(&from_nbt)),
        after_wire(input),
        hash,
    ]
}

struct Matrix {
    rows: Vec<(String, Vec<Cell>)>,
}

impl Matrix {
    fn add(&mut self, name: &str, cells: Vec<Cell>) {
        match self.rows.iter_mut().find(|(row, _)| row == name) {
            Some((_, row)) => {
                for (cell, new) in row.iter_mut().zip(cells) {
                    *cell = match (cell.take(), new) {
                        (Some(Err(error)), _) | (_, Some(Err(error))) => Some(Err(error)),
                        (Some(Ok(())), _) | (_, Some(Ok(()))) => Some(Ok(())),
                        _ => None,
                    };
                }
            }
            None => self.rows.push((name.to_owned(), cells)),
        }
    }

    fn print(&self, title: &str, failures: &mut Vec<String>) {
        println!(
            "\n== {title} ==\n{:<44} {}",
            "type",
            COLUMNS.map(|column| format!("{column:<6}")).join("")
        );
        let mut passes = [0usize; COLUMNS.len()];
        let mut totals = [0usize; COLUMNS.len()];
        for (name, cells) in &self.rows {
            let marks: String = cells
                .iter()
                .map(|cell| match cell {
                    None => "-     ",
                    Some(Ok(())) => "ok    ",
                    Some(Err(_)) => "FAIL  ",
                })
                .collect();
            println!("{name:<44} {marks}");
            for (index, cell) in cells.iter().enumerate() {
                match cell {
                    Some(Ok(())) => {
                        passes[index] += 1;
                        totals[index] += 1;
                    }
                    Some(Err(_)) if COLUMNS[index] == INFORMATIONAL => totals[index] += 1,
                    Some(Err(error)) => {
                        totals[index] += 1;
                        failures.push(format!("{title} {name} {}: {error}", COLUMNS[index]));
                    }
                    None => {}
                }
            }
        }
        let summary: Vec<String> = COLUMNS
            .iter()
            .enumerate()
            .map(|(index, column)| format!("{column} {}/{}", passes[index], totals[index]))
            .collect();
        println!("{title} passes: {}", summary.join(", "));
    }
}

fn hasher_cases() -> Vec<(&'static str, Tree, i32)> {
    let letters = (b'a'..=b'p')
        .map(|letter| ((letter as char).to_string(), Tree::Int(i32::from(letter))))
        .collect();
    vec![
        ("empty_map", Tree::Map(Vec::new()), -982207288),
        ("empty_list", Tree::List(Vec::new()), -1978007022),
        ("str_astral", Tree::Str("a\u{1F600}b".into()), 2126615229),
        ("sixteen_keys", Tree::Map(letters), 1387017585),
        (
            "nested",
            Tree::Map(vec![
                (
                    "inner".into(),
                    Tree::Map(vec![
                        ("x".into(), Tree::Str("y".into())),
                        ("n".into(), Tree::Long(-5)),
                    ]),
                ),
                ("flag".into(), Tree::Byte(1)),
                ("pos".into(), Tree::IntArray(vec![1, 2, 3])),
            ]),
            -1698105082,
        ),
        ("long_array", Tree::LongArray(vec![1 << 40, -1]), -309389825),
        ("float", Tree::Float(1.5), -1709970540),
        ("double", Tree::Double(-2.25), -17727433),
        ("bool_false", Tree::Bool(false), 828198337),
        ("byte_true", Tree::Byte(1), 1791337955),
    ]
}

fn invented_shapes() -> (Json, Vec<(&'static str, Json)>) {
    let types = vec![
        ("spike:flag", "unit", json!({})),
        ("spike:switch", "bool", json!(true)),
        ("spike:small", "byte", json!(3)),
        ("spike:big", "long", json!(1234567890123i64)),
        ("spike:exact", "double", json!(0.25)),
        ("spike:owner", "name", json!("minecraft:anyone")),
        ("spike:caption", "text", json!({"text": "hi", "bold": true})),
        ("spike:blob", "nbt", json!({"k": 1, "list": [1, 2]})),
        ("spike:spot", "position", json!([1, -2, 3])),
        (
            "spike:held",
            "stack",
            json!({"id": "minecraft:stone", "count": 3}),
        ),
        ("spike:raw", "fixed_int", json!(-7)),
    ];
    let objects = vec![
        (
            "spike:count",
            json!({"int": {"min": 0, "max": 10}}),
            json!(7),
        ),
        ("spike:tint", json!({"fixed_int": "colour"}), json!(-65536)),
        (
            "spike:ratio",
            json!({"float": {"min": 0.0, "min_exclusive": true, "max": 1.0}}),
            json!(0.5),
        ),
        (
            "spike:label",
            json!({"string": {"max": 8, "chars": [32, 126]}}),
            json!("hi"),
        ),
        (
            "spike:thing",
            json!({"entry": "item"}),
            json!("minecraft:apple"),
        ),
        ("spike:mode", json!({"word": ["off", "on"]}), json!("on")),
        (
            "spike:level",
            json!({"word": {"low": 1, "high": 5}}),
            json!("high"),
        ),
        (
            "spike:mob",
            json!({"typed_nbt": "entity_type"}),
            json!({"id": "minecraft:pig", "Age": 1}),
        ),
        (
            "spike:script",
            json!({"nbt": {"saved": "snbt"}}),
            json!("{a:1b}"),
        ),
        (
            "spike:span",
            json!({"saved_nbt": {"bounds": "int"}}),
            json!({"min": 1, "max": 4}),
        ),
        (
            "spike:same",
            json!({"saved_nbt": {"bounds": "double"}}),
            json!(2.5),
        ),
        ("spike:maybe", json!({"optional": "bool"}), json!(false)),
        (
            "spike:pack",
            json!({"saved_nbt": {"record": [{"name": "a", "shape": "bool"}]}}),
            json!({"a": true}),
        ),
        (
            "spike:unique",
            json!({"set": {"item": {"entry": "item"}}}),
            json!(["minecraft:stone", "minecraft:apple"]),
        ),
        (
            "spike:one",
            json!({"list": {"item": "bool", "min": 1, "max": 3, "single": "bare"}}),
            json!(true),
        ),
        (
            "spike:triple",
            json!({"repeat": {"item": {"int": {}}, "count": 3, "saved": "int_array"}}),
            json!([1, 2, 3]),
        ),
        (
            "spike:pair",
            json!({"repeat": {"item": "double", "count": 2}}),
            json!([0.5, 1.5]),
        ),
        (
            "spike:lookup",
            json!({"map": {"key": {"string": {}}, "value": {"int": {}}}}),
            json!({"x": 1, "y": 2}),
        ),
        (
            "spike:groups",
            json!({"multimap": {"item": {"record": [{"name": "slot", "shape": {"word": ["head", "feet"]}}, {"name": "n", "shape": {"int": {}}}]}, "key": "slot", "max": 4}}),
            json!([{"slot": "head", "n": 1}, {"slot": "feet", "n": 2}]),
        ),
        (
            "spike:parts",
            json!({"keyed_map": {"value": "own", "max": 4}}),
            json!({"spike:switch": true, "spike:count": 3}),
        ),
        (
            "spike:tests",
            json!({"keyed_map": {"value": "predicate"}}),
            json!({"spike:probe": {"n": 2}, "spike:flag": {}}),
        ),
        (
            "spike:song",
            json!({"entry_or_inline": {"registry": "item", "inline": {"record": [{"name": "n", "shape": {"int": {}}}]}}}),
            json!({"n": 4}),
        ),
        (
            "spike:named",
            json!({"entry_or_inline": {"registry": "item", "inline": null}}),
            json!("minecraft:apple"),
        ),
        (
            "spike:wire_song",
            json!({"entry_or_inline": {"registry": "item", "inline": "bool", "saved": "wire_only"}}),
            json!("minecraft:apple"),
        ),
        (
            "spike:blocks",
            json!({"entry_set": "block"}),
            json!("#minecraft:logs"),
        ),
        (
            "spike:block_list",
            json!({"entry_set": "block"}),
            json!(["minecraft:stone", "minecraft:dirt"]),
        ),
        (
            "spike:either",
            json!({"choice": {"tag": "bool", "saved": {"order": [1, 0]}, "cases": ["name", {"record": [{"name": "name", "shape": "name"}, {"name": "n", "shape": {"int": {}}}]}]}}),
            json!({"name": "minecraft:a", "n": 1}),
        ),
        (
            "spike:kind",
            json!({"choice": {"tag": {"key": "type", "word": ["dot", "line"]}, "cases": [{"record": []}, {"record": [{"name": "len", "shape": {"int": {}}}]}]}}),
            json!({"type": "line", "len": 3}),
        ),
        (
            "spike:by_item",
            json!({"choice": {"tag": {"key": "type", "entry": "item"}, "cases": [{"record": []}, {"record": [{"name": "n", "shape": {"int": {}}}]}]}}),
            json!({"type": "minecraft:stone", "n": 3}),
        ),
        (
            "spike:chest",
            json!({"slots": {"max": 4}}),
            json!([{"slot": 1, "item": {"id": "minecraft:apple"}}]),
        ),
        (
            "spike:shaped",
            json!({"bare": "n", "record": [
                {"name": "n", "shape": {"int": {}}},
                {"name": "m", "shape": {"int": {}}, "default": {"field": "n"}},
                {"name": "z", "shape": {"int": {}}, "default": 0, "write": "always"},
                {"name": "hidden", "shape": {"optional": "bool"}, "held": "no"}
            ]}),
            json!({"n": 2, "m": 5, "z": 0}),
        ),
        ("spike:alias", json!({"use": "spike_node"}), json!(4)),
    ];
    let mut shapes = serde_json::Map::new();
    let mut values = Vec::new();
    for (name, word, value) in types {
        shapes.insert(name.into(), json!(word));
        values.push((name, value));
    }
    for (name, shape, value) in objects {
        shapes.insert(name.into(), shape);
        values.push((name, value));
    }
    let file = json!({
        "nodes": {"spike_node": {"int": {"min": 0}}},
        "types": shapes,
        "predicates": {"spike:probe": {"record": [{"name": "n", "shape": {"int": {}}}]}},
    });
    (file, values)
}

fn invented_cells(walk: &Walk, node: NodeId, json: &Json) -> Vec<Cell> {
    let value = tree::from_json(json).and_then(|tree| walk.read_saved(node, &tree, Format::Json));
    let on_value = |run: &dyn Fn(&V) -> Result<(), String>| -> Cell {
        Some(
            value
                .as_ref()
                .map_err(|error| format!("json read: {error}"))
                .and_then(|value| run(value)),
        )
    };
    let wire = on_value(&|value| same_through_wire(walk, node, value, value));
    let saved = on_value(&|value| {
        let written = walk.write_saved(node, value)?;
        same_value(
            value,
            &walk.read_saved(
                node,
                &tree::from_json(&tree::to_json(&written))?,
                Format::Json,
            )?,
        )
    });
    let nbt = on_value(&|value| {
        let tag = tree::to_nbt(&walk.write_saved(node, value)?);
        same_value(
            value,
            &walk.read_saved(node, &tree::from_nbt(&tag), Format::Nbt)?,
        )
    });
    let hash = on_value(&|value| {
        let written = walk.write_saved(node, value)?;
        let again = walk.write_saved(node, &walk.read_saved(node, &written, Format::Json)?)?;
        check(tree::hash(&written) == tree::hash(&again), || {
            "the hash changes over a saved round trip".into()
        })
    });
    vec![None, wire, saved, nbt, None, None, None, None, hash]
}

#[test]
fn every_sample_walks_through_the_shape_file() {
    let registries = load("assets/mcrs/reports/registries.json");
    let names = Names::from_reports(&registries, &load("assets/mcrs/reports/names.json"));
    let shape_file = load("docs/spec/fixtures/item-component-shapes.json");
    let samples = load("docs/spec/fixtures/item-component-samples.json");
    let wire_reads = load("docs/spec/fixtures/item-component-wire-reads.json");
    let types = registry_order(&registries, "minecraft:data_component_type");
    let predicates = registry_order(&registries, "minecraft:data_component_predicate_type");
    let shapes = Shapes::parse(&shape_file, &types, &predicates).unwrap();
    let walk = Walk {
        shapes: &shapes,
        names: &names,
    };
    let mut failures = Vec::new();

    for (name, tree, expected) in hasher_cases() {
        let found = tree::hash(&tree) as i32;
        if found != expected {
            failures.push(format!("hasher {name}: {found} want {expected}"));
        }
    }

    let mut matrix = Matrix { rows: Vec::new() };
    for (name, list) in samples["samples"].as_object().unwrap() {
        let root = shapes
            .type_id(name)
            .and_then(|id| shapes.type_root(id).ok());
        for sample in list.as_array().unwrap() {
            match root {
                Some((_, node)) => matrix.add(name, sample_cells(&walk, node, sample)),
                None => failures.push(format!("{name}: no shape root")),
            }
        }
    }
    matrix.print("components", &mut failures);

    let mut predicate_matrix = Matrix { rows: Vec::new() };
    for (name, list) in samples["predicates"].as_object().unwrap() {
        for sample in list.as_array().unwrap() {
            let component = sample["type"].as_str().unwrap();
            let root = shapes
                .type_id(component)
                .and_then(|id| shapes.type_root(id).ok());
            match root {
                Some((_, node)) => predicate_matrix.add(name, sample_cells(&walk, node, sample)),
                None => failures.push(format!("predicate {name}: no root for {component}")),
            }
        }
    }
    predicate_matrix.print("predicates", &mut failures);

    for refused in samples["refused"].as_array().unwrap() {
        let name = refused["type"].as_str().unwrap();
        let node = shapes.type_root(shapes.type_id(name).unwrap()).unwrap().1;
        if let Ok(value) = read_json(&walk, node, &refused["input"]) {
            failures.push(format!("refused {name}: the saved read accepted {value:?}"));
        }
    }

    let decodes = wire_reads["decodes"].as_array().unwrap();
    let mut refused_decodes = 0;
    for case in decodes {
        let name = case["type"].as_str().unwrap();
        let node = shapes.type_root(shapes.type_id(name).unwrap()).unwrap().1;
        assert_eq!(
            case["expected"], "decode_error",
            "each recorded wire read expects a decode error"
        );
        match read_all(&walk, node, &hex(&case["wire"])) {
            Ok(value) => failures.push(format!(
                "wire read {name} {}: decoded {value:?}",
                case["wire"]
            )),
            Err(_) => refused_decodes += 1,
        }
    }
    println!("\nwire reads refused: {refused_decodes}/{}", decodes.len());

    let (invented_file, invented_values) = invented_shapes();
    let invented_types: Vec<String> = invented_values
        .iter()
        .map(|(name, _)| (*name).to_owned())
        .collect();
    let invented =
        Shapes::parse(&invented_file, &invented_types, &["spike:probe".to_owned()]).unwrap();
    let invented_walk = Walk {
        shapes: &invented,
        names: &names,
    };
    let mut invented_matrix = Matrix { rows: Vec::new() };
    for (index, (name, value)) in invented_values.iter().enumerate() {
        let node = invented.type_root(i32::try_from(index).unwrap()).unwrap().1;
        invented_matrix.add(name, invented_cells(&invented_walk, node, value));
    }
    invented_matrix.print("invented", &mut failures);
    let uncovered: Vec<&String> = shapes
        .kinds
        .keys()
        .filter(|kind| !invented.kinds.contains_key(*kind))
        .collect();
    println!("kinds of the shape file without an invented case: {uncovered:?}");

    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
