use mcrs_minecraft_data_value::data_value;
use std::collections::{BTreeMap, HashMap};

use mcrs_minecraft_codec::ObjectOnly;
use mcrs_minecraft_datapack::Pattern;
use mcrs_minecraft_resource::{
    DEFAULT_NAMESPACE, InvalidResourceLocation, ResourceLocation, ResourceLocationBuf,
};
use mcrs_minecraft_resource_pack::pack_path;
use serde::Deserialize;

use crate::atlas_notice::AtlasNotice;
use crate::resource_set::ResourceSet;
use crate::sprite_atlas::{MISSING_SPRITE, SpriteAtlas};
use crate::sprite_error::SpriteError;
use crate::sprite_image::{Rectangle, argb};

const MODEL_ATLASES: [(&str, &str, SpriteAtlas); 2] = [
    (
        "minecraft:items",
        "minecraft/atlases/items.json",
        SpriteAtlas::Item,
    ),
    (
        "minecraft:blocks",
        "minecraft/atlases/blocks.json",
        SpriteAtlas::Block,
    ),
];

const OBJECT_ATLASES: [&str; 12] = [
    "banner_patterns",
    "blocks",
    "celestials",
    "chests",
    "decorated_pot",
    "gui",
    "items",
    "map_decorations",
    "paintings",
    "particles",
    "shield_patterns",
    "shulker_boxes",
];

#[derive(Default)]
pub(crate) struct Atlases {
    model: Vec<Atlas>,
    extra: HashMap<&'static str, Atlas>,
}

struct Atlas {
    id: String,
    sprites: SpriteAtlas,
    sources: Vec<SpriteSource>,
}

enum SpriteSource {
    Directory {
        source: String,
        prefix: String,
    },
    Single {
        name: ResourceLocationBuf,
        texture: String,
    },
    Paletted(HashMap<String, Permutation>),
    Unstitch {
        texture: String,
        divisor: (f64, f64),
        regions: Vec<Region>,
    },
    Filter {
        pattern: Box<Pattern>,
        pack: String,
        reported: bool,
    },
}

struct Permutation {
    texture: String,
    mapping: Option<PaletteMapping>,
}

pub(crate) enum Origin<'a> {
    Texture(String),
    Permuted {
        texture: &'a str,
        mapping: &'a PaletteMapping,
    },
    Region {
        texture: &'a str,
        region: &'a Region,
        divisor: (f64, f64),
    },
    Missing,
}

#[derive(Deserialize)]
pub(crate) struct Region {
    sprite: ResourceLocationBuf,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Region {
    pub(crate) fn rectangle(&self, divisor: (f64, f64), image: (u32, u32)) -> Option<Rectangle> {
        let (width, height) = (f64::from(image.0), f64::from(image.1));
        let across = |value: f64| (value * width / divisor.0).floor();
        let down = |value: f64| (value * height / divisor.1).floor();
        let (x, y) = (across(self.x), down(self.y));
        let (columns, rows) = (across(self.width), down(self.height));
        let inside = x >= 0.0
            && y >= 0.0
            && columns >= 1.0
            && rows >= 1.0
            && x + columns <= width
            && y + rows <= height;
        inside.then_some(Rectangle {
            x: x as u32,
            y: y as u32,
            width: columns as u32,
            height: rows as u32,
        })
    }
}

pub(crate) enum Listing<'a> {
    Listed {
        atlas: SpriteAtlas,
        origin: Origin<'a>,
    },
    Removed,
    Unlisted,
}

fn object_atlas(location: ResourceLocation<'_>) -> Option<&'static str> {
    if location.namespace() != DEFAULT_NAMESPACE {
        return None;
    }
    OBJECT_ATLASES
        .into_iter()
        .find(|&name| name == location.path())
}

fn load_atlas(
    id: String,
    path: &str,
    sprites: SpriteAtlas,
    pack: &ResourceSet,
    notices: &mut Vec<AtlasNotice>,
) -> Atlas {
    let files = pack.files();
    let reserved = ResourceLocation::read(MISSING_SPRITE).ok();
    let mut sources = Vec::new();
    for file in files.stack(path) {
        let pack_id = files.pack_id(file);
        let ObjectOnly(definition) =
            match serde_json::from_slice::<ObjectOnly<Definition>>(&file.bytes) {
                Ok(definition) => definition,
                Err(error) => {
                    notices.push(AtlasNotice::IgnoredFile {
                        atlas: id.clone(),
                        pack: pack_id.to_owned(),
                        reason: error.to_string(),
                    });
                    continue;
                }
            };
        let origin = Definer {
            atlas: &id,
            pack: pack_id,
        };
        for ObjectOnly(source) in definition.sources {
            let source = SpriteSource::load(source, pack, &origin, notices);
            if reserved.is_some_and(|name| source.origin(pack, name).is_some()) {
                notices.push(AtlasNotice::ReservedName {
                    atlas: id.clone(),
                    pack: pack_id.to_owned(),
                });
            }
            sources.push(source);
        }
    }
    Atlas {
        id,
        sprites,
        sources,
    }
}

impl Atlases {
    pub(crate) fn load(pack: &ResourceSet, notices: &mut Vec<AtlasNotice>) -> Self {
        let model = MODEL_ATLASES
            .into_iter()
            .map(|(id, path, sprites)| load_atlas(id.to_owned(), path, sprites, pack, notices))
            .collect();
        Self {
            model,
            extra: HashMap::new(),
        }
    }

    pub(crate) fn is_object_atlas(location: ResourceLocation<'_>) -> bool {
        object_atlas(location).is_some()
    }

    pub(crate) fn find(
        &mut self,
        pack: &ResourceSet,
        name: ResourceLocation<'_>,
        notices: &mut Vec<AtlasNotice>,
    ) -> Listing<'_> {
        let mut found = Listing::Unlisted;
        for atlas in &mut self.model {
            match atlas.find(pack, name, notices) {
                listed @ Listing::Listed { .. } => return listed,
                Listing::Removed => found = Listing::Removed,
                Listing::Unlisted => {}
            }
        }
        found
    }

    pub(crate) fn find_in(
        &mut self,
        pack: &ResourceSet,
        atlas: ResourceLocation<'_>,
        sprite: ResourceLocation<'_>,
        notices: &mut Vec<AtlasNotice>,
    ) -> Option<Listing<'_>> {
        let name = object_atlas(atlas)?;
        let id = format!("{DEFAULT_NAMESPACE}:{name}");
        if let Some(index) = self.model.iter().position(|entry| entry.id == id)
            && let Some(entry) = self.model.get_mut(index)
        {
            return Some(entry.find(pack, sprite, notices));
        }
        let sprites = if name == "items" {
            SpriteAtlas::Item
        } else {
            SpriteAtlas::Block
        };
        let entry = self.extra.entry(name).or_insert_with(|| {
            load_atlas(
                id,
                &format!("{DEFAULT_NAMESPACE}/atlases/{name}.json"),
                sprites,
                pack,
                notices,
            )
        });
        Some(entry.find(pack, sprite, notices))
    }

    pub(crate) fn sprites(&self, pack: &ResourceSet) -> BTreeMap<String, Origin<'_>> {
        let sources = self.model.iter().flat_map(|atlas| &atlas.sources);
        sources.flat_map(|source| source.sprites(pack)).collect()
    }
}

impl Atlas {
    fn find(
        &mut self,
        pack: &ResourceSet,
        name: ResourceLocation<'_>,
        notices: &mut Vec<AtlasNotice>,
    ) -> Listing<'_> {
        let mut removed = false;
        for source in self.sources.iter_mut().rev() {
            if let SpriteSource::Filter {
                pattern,
                pack,
                reported,
            } = source
            {
                if removed {
                    continue;
                }
                match pattern.matches(name.namespace(), name.path()) {
                    Ok(matched) => removed = matched,
                    Err(error) if !*reported => {
                        *reported = true;
                        notices.push(AtlasNotice::FilterNotEvaluated {
                            atlas: self.id.clone(),
                            pack: pack.clone(),
                            error,
                        });
                    }
                    Err(_) => {}
                }
            } else if let Some(origin) = source.origin(pack, name) {
                return if removed {
                    Listing::Removed
                } else {
                    Listing::Listed {
                        atlas: self.sprites,
                        origin,
                    }
                };
            }
        }
        Listing::Unlisted
    }
}

struct Definer<'a> {
    atlas: &'a str,
    pack: &'a str,
}

impl Definer<'_> {
    fn texture(
        &self,
        pack: &ResourceSet,
        id: &ResourceLocationBuf,
        notices: &mut Vec<AtlasNotice>,
    ) -> String {
        let path = pack_path(id.as_location(), "textures", "png");
        if pack.get(&path).is_none() {
            notices.push(AtlasNotice::AbsentTexture {
                atlas: self.atlas.to_owned(),
                pack: self.pack.to_owned(),
                path: path.clone(),
            });
        }
        path
    }

    fn palette<T>(
        &self,
        palette: Result<T, SpriteError>,
        notices: &mut Vec<AtlasNotice>,
    ) -> Option<T> {
        palette
            .map_err(|error| {
                notices.push(AtlasNotice::BrokenPalette {
                    atlas: self.atlas.to_owned(),
                    pack: self.pack.to_owned(),
                    error,
                });
            })
            .ok()
    }
}

impl SpriteSource {
    fn load(
        source: RawSource,
        pack: &ResourceSet,
        definer: &Definer<'_>,
        notices: &mut Vec<AtlasNotice>,
    ) -> Self {
        match source {
            RawSource::Directory {
                source: DirectoryName(source),
                prefix: PathText(prefix),
            } => Self::Directory { source, prefix },
            RawSource::Single { resource, sprite } => Self::Single {
                texture: definer.texture(pack, &resource, notices),
                name: sprite.unwrap_or(resource),
            },
            RawSource::Unstitch {
                resource,
                divisor_x,
                divisor_y,
                regions: Regions(regions),
            } => Self::Unstitch {
                texture: definer.texture(pack, &resource, notices),
                divisor: (divisor_x.unwrap_or(1.0), divisor_y.unwrap_or(1.0)),
                regions,
            },
            RawSource::Filter { pattern } => Self::Filter {
                pattern: Box::new(pattern),
                pack: definer.pack.to_owned(),
                reported: false,
            },
            RawSource::PalettedPermutations {
                textures,
                palette_key,
                permutations,
                separator,
            } => {
                let separator = separator.map_or_else(|| "_".to_owned(), |PathText(text)| text);
                let base = definer.palette(Palette::load(pack, &palette_key), notices);
                let textures: Vec<_> = textures
                    .iter()
                    .map(|texture| (texture, definer.texture(pack, texture, notices)))
                    .collect();
                let mut sprites = HashMap::new();
                for (PathText(suffix), palette) in permutations {
                    let mapping = base.as_ref().and_then(|base| {
                        let mapping = Palette::load(pack, &palette)
                            .and_then(|target| PaletteMapping::create(base, &target));
                        definer.palette(mapping, notices)
                    });
                    for (texture, path) in &textures {
                        sprites.insert(
                            format!("{texture}{separator}{suffix}"),
                            Permutation {
                                texture: path.clone(),
                                mapping: mapping.clone(),
                            },
                        );
                    }
                }
                Self::Paletted(sprites)
            }
        }
    }

    fn sprites(&self, pack: &ResourceSet) -> Vec<(String, Origin<'_>)> {
        match self {
            Self::Directory { source, prefix } => pack
                .files()
                .stacks(&format!("textures/{source}"), "png")
                .filter_map(|(id, _)| {
                    let (namespace, rest) = id.split_once(':')?;
                    let texture = format!("{namespace}/textures/{source}/{rest}.png");
                    Some((
                        format!("{namespace}:{prefix}{rest}"),
                        Origin::Texture(texture),
                    ))
                })
                .collect(),
            Self::Single { name, texture } => {
                vec![(name.to_string(), Origin::Texture(texture.clone()))]
            }
            Self::Paletted(sprites) => sprites
                .iter()
                .map(|(name, Permutation { texture, mapping })| {
                    let origin =
                        mapping
                            .as_ref()
                            .map_or(Origin::Missing, |mapping| Origin::Permuted {
                                texture,
                                mapping,
                            });
                    (name.clone(), origin)
                })
                .collect(),
            Self::Unstitch {
                texture,
                divisor,
                regions,
            } => regions
                .iter()
                .map(|region| {
                    let origin = Origin::Region {
                        texture,
                        region,
                        divisor: *divisor,
                    };
                    (region.sprite.to_string(), origin)
                })
                .collect(),
            Self::Filter { .. } => Vec::new(),
        }
    }

    fn origin(&self, pack: &ResourceSet, name: ResourceLocation<'_>) -> Option<Origin<'_>> {
        match self {
            Self::Directory { source, prefix } => {
                let rest = name.path().strip_prefix(prefix.as_str())?;
                let texture = format!("{}/textures/{source}/{rest}.png", name.namespace());
                pack.get(&texture)?;
                Some(Origin::Texture(texture))
            }
            Self::Single {
                name: added,
                texture,
            } => (*added == name && pack.get(texture).is_some())
                .then(|| Origin::Texture(texture.clone())),
            Self::Paletted(sprites) => {
                let Permutation { texture, mapping } = sprites.get(&name.to_string())?;
                pack.get(texture)?;
                Some(match mapping {
                    Some(mapping) => Origin::Permuted { texture, mapping },
                    None => Origin::Missing,
                })
            }
            Self::Unstitch {
                texture,
                divisor,
                regions,
            } => {
                let region = regions.iter().rev().find(|region| region.sprite == name)?;
                pack.get(texture)?;
                Some(Origin::Region {
                    texture,
                    region,
                    divisor: *divisor,
                })
            }
            Self::Filter { .. } => None,
        }
    }
}

#[derive(Deserialize)]
struct Definition {
    sources: Vec<ObjectOnly<RawSource>>,
}

#[data_value]
#[derive(Deserialize)]
#[serde(tag = "type")]
enum RawSource {
    #[serde(
        rename = "minecraft:paletted_permutations",
        alias = "paletted_permutations"
    )]
    PalettedPermutations {
        textures: Vec<ResourceLocationBuf>,
        palette_key: ResourceLocationBuf,
        permutations: BTreeMap<PathText, ResourceLocationBuf>,
        separator: Option<PathText>,
    },
    #[serde(rename = "minecraft:directory", alias = "directory")]
    Directory {
        source: DirectoryName,
        prefix: PathText,
    },
    #[serde(rename = "minecraft:single", alias = "single")]
    Single {
        resource: ResourceLocationBuf,
        sprite: Option<ResourceLocationBuf>,
    },
    #[serde(rename = "minecraft:unstitch", alias = "unstitch")]
    Unstitch {
        resource: ResourceLocationBuf,
        divisor_x: Option<f64>,
        divisor_y: Option<f64>,
        regions: Regions,
    },
    #[serde(rename = "minecraft:filter", alias = "filter")]
    Filter { pattern: Pattern },
}

#[derive(Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(try_from = "String")]
struct PathText(String);

impl TryFrom<String> for PathText {
    type Error = InvalidResourceLocation;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        ResourceLocation::new(DEFAULT_NAMESPACE, &text)?;
        Ok(Self(text))
    }
}

#[derive(Deserialize)]
#[serde(try_from = "String")]
struct DirectoryName(String);

impl TryFrom<String> for DirectoryName {
    type Error = &'static str;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        if name.is_empty() || name.ends_with('/') {
            return Err("a source directory is not empty and does not end with `/`");
        }
        Ok(Self(name))
    }
}

#[derive(Deserialize)]
#[serde(try_from = "Vec<ObjectOnly<Region>>")]
struct Regions(Vec<Region>);

impl TryFrom<Vec<ObjectOnly<Region>>> for Regions {
    type Error = &'static str;

    fn try_from(regions: Vec<ObjectOnly<Region>>) -> Result<Self, Self::Error> {
        if regions.is_empty() {
            return Err("a list of regions is not empty");
        }
        Ok(Self(
            regions
                .into_iter()
                .map(|ObjectOnly(region)| region)
                .collect(),
        ))
    }
}

struct Palette(Vec<u32>);

impl Palette {
    fn load(pack: &ResourceSet, id: &ResourceLocationBuf) -> Result<Self, SpriteError> {
        let path = pack_path(id.as_location(), "textures/palettes", "png");
        let image = pack.files().image(&path)?;
        Ok(Self(
            image.rgba.as_chunks::<4>().0.iter().map(argb).collect(),
        ))
    }
}

#[derive(Clone)]
pub(crate) struct PaletteMapping(HashMap<u32, u32>);

impl PaletteMapping {
    fn create(base: &Palette, target: &Palette) -> Result<Self, SpriteError> {
        if base.0.len() != target.0.len() {
            return Err(SpriteError::PaletteSize {
                base: base.0.len(),
                target: target.0.len(),
            });
        }
        Ok(Self(
            base.0
                .iter()
                .zip(&target.0)
                .filter(|(key, _)| **key >> 24 != 0)
                .map(|(key, value)| (key | 0xFF00_0000, *value))
                .collect(),
        ))
    }

    pub(crate) fn apply(&self, pixel: u32) -> u32 {
        let alpha = pixel >> 24;
        if alpha == 0 {
            return pixel;
        }
        let opaque = pixel | 0xFF00_0000;
        let target = *self.0.get(&opaque).unwrap_or(&opaque);
        let target_alpha = target >> 24;
        (alpha * target_alpha / 255) << 24 | (target & 0x00FF_FFFF)
    }
}

#[cfg(test)]
pub(crate) fn permutation_count(pack: &ResourceSet) -> usize {
    let atlases = Atlases::load(pack, &mut Vec::new()).model;
    let sources = atlases.iter().flat_map(|atlas| &atlas.sources);
    sources
        .map(|source| match source {
            SpriteSource::Paletted(sprites) => sprites.len(),
            SpriteSource::Directory { .. }
            | SpriteSource::Single { .. }
            | SpriteSource::Unstitch { .. }
            | SpriteSource::Filter { .. } => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_resource_pack::{PackContents, PackError, PackFiles, StackedFiles};

    use super::*;

    const DEFINITION: &str = "minecraft/atlases/blocks.json";
    const DIRECTORY: &str = r#"{"type":"directory","source":"block","prefix":"block/"}"#;
    const PALETTED: &str = r#"{"type":"paletted_permutations","textures":["block/a"],"palette_key":"no","permutations":{"x":"no"}}"#;

    fn stacked(definitions: &[&str]) -> ResourceSet {
        let mut packs = definitions.iter().enumerate().map(|(index, sources)| {
            let mut files = vec![(format!("assets/{DEFINITION}"), sources.as_bytes().to_vec())];
            if index == 0 {
                files.extend(["a", "ab", "b"].map(|name| {
                    (
                        format!("assets/minecraft/textures/block/{name}.png"),
                        Vec::new(),
                    )
                }));
            }
            PackContents {
                id: format!("pack{index}"),
                files,
            }
        });
        let base = packs.next().unwrap().files;
        let StackedFiles { files, diagnostics } = PackFiles::from_packs(base, packs.collect());
        assert_eq!(diagnostics, []);
        ResourceSet::from(files)
    }

    fn definition(sources: &[&str]) -> String {
        format!(r#"{{"sources":[{}]}}"#, sources.join(","))
    }

    fn single(resource: &str, sprite: &str) -> String {
        format!(r#"{{"type":"single","resource":"block/{resource}","sprite":"block/{sprite}"}}"#)
    }

    fn filter(pattern: &str) -> String {
        format!(r#"{{"type":"filter","pattern":{{{pattern}}}}}"#)
    }

    fn unstitch(resource: &str, sprite: &str) -> String {
        format!(
            r#"{{"type":"unstitch","resource":"block/{resource}","divisor_x":null,"regions":[{{"sprite":"block/{sprite}","x":0,"y":0,"width":1,"height":1,"no":1}}]}}"#
        )
    }

    type Case = (Vec<String>, [&'static str; 3]);

    fn broken_cases() -> Vec<Case> {
        let base = definition(&[DIRECTORY]);
        ["", "[]", r#"{"sources":[{"type":"no"}]}"#]
            .map(str::to_owned)
            .into_iter()
            .chain([
                definition(&[&single("a", "b"), r#"{"type":"no"}"#]),
                definition(&[&filter(""), &filter(r#""path":"(""#)]),
                format!("{},", definition(&[&single("a", "b")])),
                definition(&[r#"{"type":"directory","source":"block/","prefix":""}"#]),
                format!("[[{}]]", single("a", "b")),
                definition(&[r#"["single","block/a","block/b"]"#]),
                definition(&[
                    r#"{"type":"unstitch","resource":"block/a","regions":[["block/b",0,0,1,1]]}"#,
                ]),
                definition(&[r#"{"type":"filter","pattern":[null,"a"]}"#]),
            ])
            .map(|broken| {
                (
                    vec![base.clone(), broken, definition(&[])],
                    ["a", "ab", "b"],
                )
            })
            .collect()
    }

    fn accepted_cases() -> Vec<Case> {
        let base = definition(&[DIRECTORY]);
        let unknown_and_null = concat!(
            r#"{"no":1,"sources":["#,
            r#"{"type":"minecraft:single","resource":"block/b","sprite":null,"no":1},"#,
            r#"{"type":"minecraft:filter","pattern":{"path":"/b","namespace":null,"no":1},"no":1},"#,
            r#"{"type":"minecraft:directory","source":"no","prefix":"","no":1}]}"#
        );
        vec![
            (
                vec![base.clone(), definition(&[&single("b", "a")])],
                ["b", "ab", "b"],
            ),
            (
                vec![definition(&[&single("b", "a"), DIRECTORY])],
                ["a", "ab", "b"],
            ),
            (
                vec![base.clone(), definition(&[&filter(r#""path":"k/a""#)])],
                ["removed", "removed", "b"],
            ),
            (
                vec![
                    base.clone(),
                    definition(&[&filter(r#""path":"a""#), &single("a", "a")]),
                ],
                ["a", "removed", "b"],
            ),
            (
                vec![definition(&[&filter(""), DIRECTORY])],
                ["a", "ab", "b"],
            ),
            (
                vec![
                    base.clone(),
                    definition(&[&filter(r#""namespace":"foo","path":"a""#)]),
                    definition(&[&filter(r#""path":"textures/block/a""#)]),
                ],
                ["a", "ab", "b"],
            ),
            (
                vec![
                    base.clone(),
                    definition(&[&filter(r#""path":"a""#), &unstitch("b", "a")]),
                ],
                ["region of b", "removed", "b"],
            ),
            (
                vec![
                    base.clone(),
                    definition(&[&unstitch("b", "a"), &filter(r#""path":"a""#)]),
                ],
                ["removed", "removed", "b"],
            ),
            (
                vec![base.clone(), unknown_and_null.to_owned()],
                ["a", "ab", "removed"],
            ),
        ]
    }

    fn reported_cases() -> Vec<(Case, &'static str)> {
        let base = definition(&[DIRECTORY]);
        vec![
            (
                (
                    vec![base.clone(), definition(&[&single("no", "a")])],
                    ["a", "ab", "b"],
                ),
                "absent texture",
            ),
            (
                (
                    vec![base.clone(), definition(&[&unstitch("no", "a")])],
                    ["a", "ab", "b"],
                ),
                "absent texture",
            ),
            (
                (
                    vec![
                        base.clone(),
                        definition(&[
                            r#"{"type":"paletted_permutations","textures":["block/a"],"palette_key":"no","permutations":{"b":"no"},"separator":""}"#,
                        ]),
                    ],
                    ["a", "missing", "b"],
                ),
                "broken palette",
            ),
            (
                (
                    vec![
                        base,
                        definition(&[&filter(r#""path":"(?:(?=.?).?){40}!""#)]),
                    ],
                    ["a", "ab", "b"],
                ),
                "filter not evaluated",
            ),
        ]
    }

    fn lookup(
        atlases: &mut Atlases,
        pack: &ResourceSet,
        notices: &mut Vec<AtlasNotice>,
    ) -> [String; 3] {
        ["block/a", "block/ab", "block/b"].map(|name| {
            match atlases.find(pack, ResourceLocation::read(name).unwrap(), notices) {
                Listing::Listed {
                    origin: Origin::Texture(texture),
                    ..
                } => texture,
                Listing::Listed {
                    origin: Origin::Region { texture, .. },
                    ..
                } => format!("region of {texture}"),
                Listing::Listed {
                    origin: Origin::Missing,
                    ..
                } => "missing".to_owned(),
                Listing::Listed { .. } => "permuted".to_owned(),
                Listing::Removed => "removed".to_owned(),
                Listing::Unlisted => "unlisted".to_owned(),
            }
        })
    }

    #[test]
    fn the_definitions_of_several_packs_join_from_the_lowest_pack() {
        let accepted = accepted_cases().into_iter().map(|case| (case, None));
        let reported = reported_cases()
            .into_iter()
            .map(|(case, notice)| (case, Some(notice)));
        let broken = broken_cases()
            .into_iter()
            .map(|case| (case, Some("ignored file")));
        for ((definitions, expected), notice) in accepted.chain(reported).chain(broken) {
            let texts: Vec<&str> = definitions.iter().map(String::as_str).collect();
            let pack = stacked(&texts);
            let mut notices = Vec::new();
            let mut atlases = Atlases::load(&pack, &mut notices);
            let found = lookup(&mut atlases, &pack, &mut notices);
            let reported: Vec<_> = notices
                .iter()
                .map(|notice| {
                    let (kind, atlas, pack) = match notice {
                        AtlasNotice::IgnoredFile { atlas, pack, .. } => {
                            ("ignored file", atlas, pack)
                        }
                        AtlasNotice::BrokenPalette { atlas, pack, .. } => {
                            ("broken palette", atlas, pack)
                        }
                        AtlasNotice::AbsentTexture { atlas, pack, .. } => {
                            ("absent texture", atlas, pack)
                        }
                        AtlasNotice::FilterNotEvaluated { atlas, pack, .. } => {
                            ("filter not evaluated", atlas, pack)
                        }
                        AtlasNotice::ReservedName { .. } | AtlasNotice::AbsentFrames { .. } => {
                            panic!("{definitions:?}: {notice}")
                        }
                    };
                    assert_eq!(
                        (atlas.as_str(), pack.as_str()),
                        ("minecraft:blocks", "pack1")
                    );
                    kind
                })
                .collect();
            assert_eq!(reported, Vec::from_iter(notice), "{definitions:?}");
            let path = |name: &str| format!("minecraft/textures/block/{name}.png");
            let expected = expected.map(|name| match name {
                "removed" | "missing" => name.to_owned(),
                name => match name.strip_prefix("region of ") {
                    Some(name) => format!("region of {}", path(name)),
                    None => path(name),
                },
            });
            assert_eq!(found, expected, "{definitions:?}");
        }
    }

    #[test]
    fn a_source_without_its_palette_gives_the_missing_texture_in_every_pack() {
        let paletted = definition(&[PALETTED, DIRECTORY]);
        for (definitions, pack) in [
            (vec![paletted.as_str()], "vanilla"),
            (vec![r#"{"sources":[]}"#, paletted.as_str()], "pack1"),
        ] {
            let mut notices = Vec::new();
            let atlases = Atlases::load(&stacked(&definitions), &mut notices);
            assert_eq!(atlases.model[1].sources.len(), 2);
            assert_eq!(
                notices,
                [AtlasNotice::BrokenPalette {
                    atlas: "minecraft:blocks".to_owned(),
                    pack: pack.to_owned(),
                    error: SpriteError::Pack(PackError::Missing {
                        path: "minecraft/textures/palettes/no.png".to_owned(),
                    }),
                }]
            );
        }
    }

    #[test]
    fn a_palette_mapping_scales_alpha_and_leaves_unknown_colours_alone() {
        let mapping = PaletteMapping::create(
            &Palette(vec![0xFF11_2233, 0x0000_0000]),
            &Palette(vec![0x8044_5566, 0xFF00_0000]),
        )
        .unwrap();
        assert_eq!(mapping.apply(0xFF11_2233), 0x8044_5566);
        assert_eq!(mapping.apply(0x8011_2233), 0x4044_5566);
        assert_eq!(mapping.apply(0x00AA_BBCC), 0x00AA_BBCC);
        assert_eq!(mapping.apply(0xFFAA_BBCC), 0xFFAA_BBCC);
        assert!(PaletteMapping::create(&Palette(vec![1]), &Palette(vec![1, 2])).is_err());
    }
}
