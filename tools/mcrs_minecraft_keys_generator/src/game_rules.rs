use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::Deserialize;

use mcrs_minecraft_reports::ReportError;

use crate::constant_name;
use crate::error::KeysError;

pub const DEFINITIONS: &str = "assets/mcrs/registry_definition/game_rule.json";
pub const DEFINITION_FILE: &str =
    "crates/data/world/mcrs_minecraft_game_rule/src/game_rule_table.rs";
pub const REGISTRY: &str = "minecraft:game_rule";

#[derive(Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
enum Definition {
    #[serde(rename = "boolean")]
    Bool {
        category: String,
        default: bool,
        #[serde(default)]
        required_features: Vec<String>,
    },
    #[serde(rename = "integer")]
    Int {
        category: String,
        default: i32,
        min: i32,
        max: i32,
        #[serde(default)]
        required_features: Vec<String>,
    },
}

pub fn definition_impl(json: &str) -> Result<String, KeysError> {
    let definitions: BTreeMap<String, Definition> =
        serde_json::from_str(json).map_err(|source| ReportError::Definitions {
            definitions: DEFINITIONS.to_owned(),
            source,
        })?;
    let mut out = String::from(
        "use crate::{GameRuleCategory, GameRuleDefinition, GameRuleValueType};\n\
         use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;\n\
         use mcrs_minecraft_resource::rl;\n\n\
         impl GameRuleDefinition {\n\
         #[expect(clippy::too_many_lines, reason = \"one arm per game rule the game ships\")]\n\
         pub const fn of(rule: GameRule) -> &'static Self {\n\
         match rule {\n",
    );
    for (name, definition) in &definitions {
        let rule = constant_name::variant(&constant_name::constant(REGISTRY, name)?);
        let (category, value, features) = match definition {
            Definition::Bool {
                category,
                default,
                required_features,
            } => (
                category,
                format!("GameRuleValueType::Bool {{ default: {default} }}"),
                required_features,
            ),
            Definition::Int {
                category,
                default,
                min,
                max,
                required_features,
            } => (
                category,
                format!("GameRuleValueType::Int {{ default: {default}, min: {min}, max: {max} }}"),
                required_features,
            ),
        };
        let category = category
            .strip_prefix("minecraft:")
            .map(|path| constant_name::variant(&path.to_ascii_uppercase()))
            .ok_or_else(|| KeysError::RuleCategory {
                definitions: DEFINITIONS,
                name: name.clone(),
                category: category.clone(),
            })?;
        let features: String = features
            .iter()
            .map(|feature| format!("rl!(\"{feature}\"), "))
            .collect();
        let _ = write!(
            out,
            "GameRule::{rule} => &GameRuleDefinition {{\n\
             category: GameRuleCategory::{category},\n\
             value: {value},\n\
             required_features: &[{features}],\n\
             }},\n"
        );
    }
    out.push_str("}\n}\n}\n");
    Ok(out)
}
