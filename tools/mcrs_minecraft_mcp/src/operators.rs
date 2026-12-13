use mcrs_minecraft_profile::offline_player_uuid;
use serde_json::Value;
use serde_json::json;

pub fn operators_json(names: &[&str]) -> String {
    let operators: Vec<Value> = names
        .iter()
        .map(|name| {
            json!({ "uuid": offline_player_uuid(name).to_string(), "name": name, "level": 4, "bypassesPlayerLimit": false })
        })
        .collect();
    Value::Array(operators).to_string()
}
