use std::sync::LazyLock;

use mcrs_minecraft_font::{ClientLanguage, Font, FontOptions};
use mcrs_minecraft_resource_pack::PackFiles;
use mcrs_minecraft_resource_set::resource_set::ResourceSet;
use serde::{Deserialize, Serialize};

use mcrs_minecraft_gui_atlas::inflate_zip;

pub fn corpus_font() -> &'static Font {
    static FONT: LazyLock<Font> = LazyLock::new(|| {
        Font::load(
            ResourceSet::corpus().files(),
            FontOptions::default(),
            inflate_zip,
        )
        .unwrap()
        .font
    });
    &FONT
}

pub fn corpus_language() -> &'static ClientLanguage {
    static LANGUAGE: LazyLock<ClientLanguage> =
        LazyLock::new(|| ClientLanguage::load(ResourceSet::corpus().files()).unwrap());
    &LANGUAGE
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

pub fn font_of_one_provider(include: &str, kind: &str, ordinal: usize) -> Font {
    let corpus = ResourceSet::corpus().files();
    let included: Definition = serde_json::from_slice(
        corpus
            .read(&format!("minecraft/font/{include}.json"))
            .unwrap(),
    )
    .unwrap();
    let provider = included
        .providers
        .into_iter()
        .filter(|provider| provider.kind == kind)
        .nth(ordinal)
        .unwrap();
    let (path, folder) = match &provider.file {
        Some(file) => (file.clone(), "textures/"),
        None => (provider.hex_file.clone().unwrap(), ""),
    };
    let (namespace, rest) = path.split_once(':').unwrap();
    let file = format!("{namespace}/{folder}{rest}");
    let mut pack = PackFiles::default();
    pack.add_file(&file, corpus.read(&file).unwrap().to_vec())
        .unwrap();
    let only = Definition {
        providers: vec![provider],
    };
    pack.add_file(
        "minecraft/font/default.json",
        serde_json::to_vec(&only).unwrap(),
    )
    .unwrap();
    Font::load(&pack, FontOptions::default(), inflate_zip)
        .unwrap()
        .font
}
