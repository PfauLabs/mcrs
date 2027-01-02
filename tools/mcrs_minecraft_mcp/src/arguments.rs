use std::path::PathBuf;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Map;
use serde_json::Value;

use crate::error::McpError;

pub(crate) fn read<T: DeserializeOwned>(arguments: &Value) -> Result<T, McpError> {
    let empty = Value::Object(Map::new());
    let arguments = if arguments.is_null() {
        &empty
    } else {
        arguments
    };
    T::deserialize(arguments).map_err(McpError::Arguments)
}

#[derive(Deserialize)]
pub(crate) struct Build {
    pub(crate) workdir: Option<PathBuf>,
    #[serde(default = "every_target")]
    pub(crate) targets: Vec<String>,
}

fn every_target() -> Vec<String> {
    vec!["server".to_owned(), "client".to_owned()]
}

#[derive(Deserialize)]
pub(crate) struct ServerStart {
    pub(crate) workdir: Option<PathBuf>,
    pub(crate) kind: Option<String>,
    pub(crate) world: Option<String>,
    pub(crate) seed: Option<String>,
    pub(crate) gamemode: Option<String>,
    #[serde(default)]
    pub(crate) ops: Vec<String>,
    #[serde(default)]
    pub(crate) env: Map<String, Value>,
}

#[derive(Deserialize)]
pub(crate) struct ClientStart {
    pub(crate) workdir: Option<PathBuf>,
    pub(crate) server: String,
    pub(crate) username: Option<String>,
    pub(crate) offscreen: Option<String>,
    #[serde(default)]
    pub(crate) window: bool,
    #[serde(default)]
    pub(crate) headless: bool,
    #[serde(default)]
    pub(crate) env: Map<String, Value>,
}

#[derive(Deserialize)]
pub(crate) struct Stop {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) force: bool,
}

#[derive(Deserialize)]
pub(crate) struct List {
    #[serde(default)]
    pub(crate) everyone: bool,
}

#[derive(Deserialize)]
pub(crate) struct Logs {
    pub(crate) id: String,
    pub(crate) grep: Option<String>,
    pub(crate) level: Option<Level>,
    pub(crate) limit: Option<u64>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Level {
    Error,
    Warn,
}

#[derive(Deserialize)]
pub(crate) struct Wait {
    pub(crate) id: String,
    pub(crate) until: String,
    pub(crate) timeout_s: Option<u64>,
}

#[derive(Deserialize)]
pub(crate) struct Command {
    pub(crate) id: String,
    pub(crate) commands: Commands,
    pub(crate) window_ms: Option<u64>,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum Commands {
    One(String),
    Many(Vec<String>),
}

#[derive(Deserialize)]
pub(crate) struct Screenshot {
    pub(crate) id: String,
    pub(crate) max_px: Option<u32>,
    pub(crate) wait: Option<bool>,
}

#[derive(Deserialize)]
pub(crate) struct ClientState {
    pub(crate) id: String,
    pub(crate) query: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct ClientInput {
    pub(crate) id: String,
    pub(crate) actions: Vec<String>,
}
