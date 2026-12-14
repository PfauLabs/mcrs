use std::sync::LazyLock;

use mcrs_minecraft_font::{ClientLanguage, Font, FontOptions};
use mcrs_minecraft_resource_pack::PackFiles;
use mcrs_minecraft_resource_set::resource_set::ResourceSet;
use serde::{Deserialize, Serialize};

use mcrs_minecraft_gui_atlas::inflate_zip;

pub fn corpus_font() -> Option<&'static Font> {
    static FONT: LazyLock<Option<Font>> = LazyLock::new(|| {
        Font::load(
            ResourceSet::corpus().ok()?.files(),
            FontOptions::default(),
            inflate_zip,
        )
        .ok()
        .map(|loaded| loaded.font)
    });
    FONT.as_ref()
}

pub fn corpus_language() -> Option<&'static ClientLanguage> {
    static LANGUAGE: LazyLock<Option<ClientLanguage>> =
        LazyLock::new(|| ClientLanguage::load(ResourceSet::corpus().ok()?.files()).ok());
    LANGUAGE.as_ref()
}

#[derive(Serialize, Deserialize)]
struct Overrides {
    from: String,
    to: String,
    left: i32,
    right: i32,
}

#[derive(Serialize, Deserialize)]
struct Provider {
    #[serde(rename = "type")]
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hex_file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    height: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ascent: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    chars: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    size_overrides: Option<Vec<Overrides>>,
}

#[derive(Serialize, Deserialize)]
struct Definition {
    providers: Vec<Provider>,
}

pub fn font_of_one_provider(include: &str, kind: &str, ordinal: usize) -> Option<Font> {
    let corpus = ResourceSet::corpus().ok()?.files();
    let included: Definition = serde_json::from_slice(
        corpus
            .read(&format!("minecraft/font/{include}.json"))
            .ok()?,
    )
    .ok()?;
    let provider = included
        .providers
        .into_iter()
        .filter(|provider| provider.kind == kind)
        .nth(ordinal)?;
    let (path, folder) = match &provider.file {
        Some(file) => (file.clone(), "textures/"),
        None => (provider.hex_file.clone()?, ""),
    };
    let (namespace, rest) = path.split_once(':')?;
    let file = format!("{namespace}/{folder}{rest}");
    let mut pack = PackFiles::default();
    pack.add_file(&file, corpus.read(&file).ok()?.to_vec())
        .ok()?;
    let only = Definition {
        providers: vec![provider],
    };
    pack.add_file(
        "minecraft/font/default.json",
        serde_json::to_vec(&only).ok()?,
    )
    .ok()?;
    Font::load(&pack, FontOptions::default(), inflate_zip)
        .ok()
        .map(|loaded| loaded.font)
}
