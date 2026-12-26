use mcrs_minecraft_data_value::{DataValue, DataValueRef};

pub fn sorted_json(json: &str) -> serde_json::Result<String> {
    let value: DataValue = serde_json::from_str(json)?;
    Ok(render(value.as_ref()))
}

fn render(view: DataValueRef<'_>) -> String {
    if let Some(entries) = view.entries() {
        let mut fields: Vec<_> = entries
            .map(|(key, value)| format!("{key:?}:{}", render(value)))
            .collect();
        fields.sort();
        format!("{{{}}}", fields.join(","))
    } else if let Some(items) = view.items() {
        format!("[{}]", items.map(render).collect::<Vec<_>>().join(","))
    } else {
        format!("{view:?}")
    }
}
