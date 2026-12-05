use std::path::PathBuf;

use base64::Engine;
use serde_json::Value;
use serde_json::json;

pub enum Output {
    Text(String),
    Image {
        path: PathBuf,
        png: Vec<u8>,
        caption: String,
    },
}

pub fn to_mcp(result: Result<Output, String>) -> Value {
    let is_error = result.is_err();
    let content = match result {
        Ok(Output::Text(text)) | Err(text) => json!([{ "type": "text", "text": text }]),
        Ok(Output::Image { path, png, caption }) => json!([
            { "type": "image", "mimeType": "image/png",
              "data": base64::engine::general_purpose::STANDARD.encode(png) },
            { "type": "text", "text": format!("{}\n{caption}", path.display()) },
        ]),
    };
    json!({ "content": content, "isError": is_error })
}
