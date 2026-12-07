use std::collections::BTreeMap;

use serde_json::Value as Json;

#[derive(Debug, Default)]
pub struct Names {
    pub by_id: BTreeMap<String, Vec<String>>,
}

impl Names {
    pub fn from_reports(registries: &Json, names: &Json) -> Self {
        let mut by_id: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (registry, body) in registries.as_object().into_iter().flatten() {
            let mut list = Vec::new();
            for (entry, data) in body
                .get("entries")
                .and_then(Json::as_object)
                .into_iter()
                .flatten()
            {
                if let Some(id) = data.get("protocol_id").and_then(Json::as_u64) {
                    let id = id as usize;
                    if list.len() <= id {
                        list.resize(id + 1, String::new());
                    }
                    list[id] = entry.clone();
                }
            }
            by_id.insert(registry.clone(), list);
        }
        for (registry, list) in names
            .get("entries")
            .and_then(Json::as_object)
            .into_iter()
            .flatten()
        {
            let list = list
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Json::as_str)
                .map(str::to_owned)
                .collect();
            by_id.entry(registry.clone()).or_insert(list);
        }
        Names { by_id }
    }

    pub fn name(&self, registry: &str, id: i32) -> Result<&str, String> {
        usize::try_from(id)
            .ok()
            .and_then(|id| self.by_id.get(registry)?.get(id))
            .filter(|name| !name.is_empty())
            .map(String::as_str)
            .ok_or_else(|| format!("{registry} has no id {id}"))
    }

    pub fn id(&self, registry: &str, name: &str) -> Result<i32, String> {
        let name = namespaced(name);
        self.by_id
            .get(registry)
            .and_then(|list| list.iter().position(|entry| *entry == name))
            .and_then(|id| i32::try_from(id).ok())
            .ok_or_else(|| format!("{registry} has no entry {name}"))
    }
}

pub fn namespaced(name: &str) -> String {
    if name.contains(':') {
        name.to_owned()
    } else {
        format!("minecraft:{name}")
    }
}
