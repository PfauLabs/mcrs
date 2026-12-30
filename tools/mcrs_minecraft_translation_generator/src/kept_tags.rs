use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use serde::Deserialize;

use crate::remap::{Result, invalid, read_json};

#[derive(Deserialize)]
struct ClientList {
    protocols: Vec<i32>,
    tags: BTreeMap<String, BTreeMap<String, ClientTag>>,
}

#[derive(Deserialize)]
struct ClientTag {
    last_protocol: Option<i32>,
}

pub(crate) fn kept_tags(translation: &Path) -> Result<String> {
    let list: ClientList = read_json(&translation.join("manifest/client_tags.json"))?;
    let mut kept: BTreeMap<(&str, &str), BTreeSet<i32>> = BTreeMap::new();
    let mut core = Vec::with_capacity(list.protocols.len());
    for &protocol in &list.protocols {
        let path = translation
            .join(protocol.to_string())
            .join("core_tags.json");
        let tags: BTreeMap<String, Vec<String>> = read_json(&path)?;
        core.push((protocol, tags));
    }
    for (protocol, registries) in &core {
        for (registry, tags) in registries {
            for tag in tags {
                kept.entry((registry, tag)).or_default().insert(*protocol);
            }
        }
    }
    for (registry, tags) in &list.tags {
        for (tag, client) in tags {
            let last = client.last_protocol.unwrap_or(i32::MAX);
            let protocols = list.protocols.iter().filter(|&&protocol| protocol <= last);
            kept.entry((registry, tag)).or_default().extend(protocols);
        }
    }
    let mut rows = String::new();
    for ((registry, tag), protocols) in &kept {
        let runs = list
            .protocols
            .chunk_by(|a, b| protocols.contains(a) == protocols.contains(b));
        for run in runs {
            let (Some(first), Some(last)) = (run.first(), run.last()) else {
                continue;
            };
            if protocols.contains(first) {
                writeln!(
                    rows,
                    "KeptTag {{ registry: {registry:?}, tag: {tag:?}, first: {first}, last: {last} }},"
                )
                .map_err(invalid)?;
            }
        }
    }
    Ok(format!(
        "pub struct KeptTag {{ pub registry: &'static str, pub tag: &'static str, pub first: i32, pub last: i32 }}\n\
         pub static KEPT_TAG_PROTOCOLS: &[i32] = &{:?};\n\
         pub static KEPT_TAGS: &[KeptTag] = &[\n{rows}];\n",
        list.protocols
    ))
}
