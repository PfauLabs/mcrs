use std::path::PathBuf;

use base64::Engine;
use serde_json::Value;
use serde_json::json;

use crate::error::McpError;

pub enum Output {
    Text(String),
    Image {
        path: PathBuf,
        png: Vec<u8>,
        caption: String,
    },
}

pub fn to_mcp(result: Result<Output, McpError>) -> Value {
    let is_error = result.is_err();
    let content = match result {
        Ok(Output::Text(text)) => json!([{ "type": "text", "text": text }]),
        Err(error) => json!([{ "type": "text", "text": error.to_string() }]),
        Ok(Output::Image { path, png, caption }) => json!([
            { "type": "image", "mimeType": "image/png",
              "data": base64::engine::general_purpose::STANDARD.encode(png) },
            { "type": "text", "text": format!("{}\n{caption}", path.display()) },
        ]),
    };
    json!({ "content": content, "isError": is_error })
}
