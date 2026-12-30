use mcrs_minecraft_data_value::data_value;
use std::collections::{BTreeMap, HashMap};

use mcrs_minecraft_codec::ObjectOnly;
use mcrs_minecraft_datapack::Pattern;
use mcrs_minecraft_resource::{
    DEFAULT_NAMESPACE, InvalidResourceLocation, ResourceLocation, ResourceLocationBuf, rl,
};
use mcrs_minecraft_resource_pack::{RgbaImage, pack_path};
use serde::Deserialize;

use crate::atlas_notice::AtlasNotice;
use crate::resource_set::ResourceSet;
use crate::sprite_atlas::{MISSING_SPRITE, SpriteAtlas};
use crate::sprite_error::SpriteError;
use crate::sprite_image::{Rectangle, argb, crop_image, rgba};

const MODEL_ATLASES: [(ResourceLocation<'static>, SpriteAtlas); 2] = [
    (rl!("minecraft:items"), SpriteAtlas::Item),
    (rl!("minecraft:blocks"), SpriteAtlas::Block),
];

#[derive(Default)]
pub(crate) struct Atlases(Vec<ModelAtlas>);

struct ModelAtlas {
    sprites: SpriteAtlas,
    atlas: AtlasSources,
}

pub struct AtlasSources {
    id: String,
    sources: Vec<SpriteSource>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpriteMetadata<'a> {
    pub path: String,
    pub pack: &'a str,
    pub bytes: &'a [u8],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtlasSprite<'a> {
    pub image: RgbaImage,
    pub metadata: Option<SpriteMetadata<'a>>,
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
        let across = |value: f64| (width / divisor.0 * value).floor();
        let down = |value: f64| (height / divisor.1 * value).floor();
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

pub(crate) enum Listing<T> {
    Listed(T),
    Removed,
    Unlisted,
}

impl Atlases {
    pub(crate) fn load(pack: &ResourceSet, notices: &mut Vec<AtlasNotice>) -> Self {
        let atlases = MODEL_ATLASES
            .into_iter()
            .map(|(atlas, sprites)| ModelAtlas {
                sprites,
                atlas: AtlasSources::load(pack, atlas, notices),
            })
            .collect();
        Self(atlases)
    }

    pub(crate) fn find(
        &mut self,
        pack: &ResourceSet,
        name: ResourceLocation<'_>,
        notices: &mut Vec<AtlasNotice>,
    ) -> Listing<(SpriteAtlas, Origin<'_>)> {
        let mut found = Listing::Unlisted;
        for model in &mut self.0 {
            match model.atlas.find(pack, name, notices) {
                Listing::Listed(origin) => return Listing::Listed((model.sprites, origin)),
                Listing::Removed => found = Listing::Removed,
                Listing::Unlisted => {}
            }
        }
        found
    }

    pub(crate) fn sprites(&self, pack: &ResourceSet) -> BTreeMap<String, Origin<'_>> {
        let sources = self.0.iter().flat_map(|model| &model.atlas.sources);
        sources.flat_map(|source| source.sprites(pack)).collect()
    }
}

impl AtlasSources {
    #[must_use]
    pub fn load(
        pack: &ResourceSet,
        atlas: ResourceLocation<'_>,
        notices: &mut Vec<AtlasNotice>,
    ) -> Self {
        let id = atlas.to_string();
        let path = pack_path(atlas, "atlases", "json");
        let files = pack.files();
        let reserved = ResourceLocation::read(MISSING_SPRITE).ok();
        let mut sources = Vec::new();
        for file in files.stack(&path) {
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
        Self { id, sources }
    }

    pub fn sprite<'a>(
        &mut self,
        pack: &'a ResourceSet,
        name: ResourceLocation<'_>,
        limit: u32,
        notices: &mut Vec<AtlasNotice>,
    ) -> Result<AtlasSprite<'a>, SpriteError> {
        let Listing::Listed(origin) = self.find(pack, name, notices) else {
            return Err(SpriteError::NotInAtlas {
                id: name.to_string(),
                atlas: self.id.clone(),
            });
        };
        let image = read_origin(pack, name, &origin, Some(limit))?;
        let files = pack.files();
        let metadata = match origin {
            Origin::Texture(texture) => files.metadata(&texture).map(|file| SpriteMetadata {
                path: texture,
                pack: files.pack_id(file),
                bytes: file.bytes.as_slice(),
            }),
            Origin::Permuted { .. } | Origin::Region { .. } | Origin::Missing => None,
        };
        Ok(AtlasSprite { image, metadata })
    }

    fn find(
        &mut self,
        pack: &ResourceSet,
        name: ResourceLocation<'_>,
        notices: &mut Vec<AtlasNotice>,
    ) -> Listing<Origin<'_>> {
        if name == MISSING_SPRITE {
            return Listing::Unlisted;
        }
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
                    Listing::Listed(origin)
                };
            }
        }
        Listing::Unlisted
    }
}

pub(crate) fn read_origin(
    pack: &ResourceSet,
    name: ResourceLocation<'_>,
    origin: &Origin<'_>,
    limit: Option<u32>,
) -> Result<RgbaImage, SpriteError> {
    let files = pack.files();
    let whole = |texture: &str| match limit {
        Some(limit) => files.image_within(texture, limit),
        None => files.image(texture),
    };
    match origin {
        Origin::Texture(texture) => Ok(whole(texture)?),
        Origin::Permuted { texture, mapping } => {
            let mut image = whole(texture)?;
            mapping.recolor(&mut image.rgba);
            Ok(image)
        }
        Origin::Region {
            texture,
            region,
            divisor,
        } => {
            let image = files.image(texture)?;
            let Some(rectangle) = region.rectangle(*divisor, (image.width, image.height)) else {
                return Err(SpriteError::RegionOutOfBounds {
                    id: name.to_string(),
                    path: (*texture).to_owned(),
                    image: (image.width, image.height),
                });
            };
            if let Some(limit) = limit
                && rectangle.width.max(rectangle.height) > limit
            {
                return Err(SpriteError::RegionTooLarge {
                    id: name.to_string(),
                    region: (rectangle.width, rectangle.height),
                    limit,
                });
            }
            Ok(crop_image(&image, &rectangle))
        }
        Origin::Missing => Err(SpriteError::BrokenPalette {
            id: name.to_string(),
        }),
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

    pub(crate) fn recolor(&self, pixels: &mut [u8]) {
        for pixel in pixels.as_chunks_mut::<4>().0 {
            *pixel = rgba(self.apply(argb(pixel)));
        }
    }
}

#[cfg(test)]
pub(crate) fn permutation_count(pack: &ResourceSet) -> usize {
    let atlases = Atlases::load(pack, &mut Vec::new()).0;
    let sources = atlases.iter().flat_map(|model| &model.atlas.sources);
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
    use mcrs_minecraft_resource_pack::{
        PackContents, PackError, PackFiles, PngError, StackedFiles,
    };

    use super::*;
    use crate::sprite_image::encoded_rgba;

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
                Listing::Listed((_, Origin::Texture(texture))) => texture,
                Listing::Listed((_, Origin::Region { texture, .. })) => {
                    format!("region of {texture}")
                }
                Listing::Listed((_, Origin::Missing)) => "missing".to_owned(),
                Listing::Listed(_) => "permuted".to_owned(),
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
            assert_eq!(atlases.0[1].atlas.sources.len(), 2);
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

    fn solid_png(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
        let pixels = color.repeat((width * height) as usize);
        encoded_rgba(width, height, &pixels)
    }

    fn gui_sprite_fixture() -> ResourceSet {
        let gui_json = |sources: &[&str]| definition(sources).into_bytes();
        let file = |path: &str, bytes: Vec<u8>| (format!("assets/minecraft/{path}"), bytes);
        let sheet: Vec<u8> = (0..2)
            .flat_map(|y| (0..4).flat_map(move |x| [x * 40, y * 80, 10, 255]))
            .collect();
        let mut base = vec![file(
            "atlases/gui.json",
            gui_json(&[
                r#"{"type":"directory","source":"gui/sprites","prefix":""}"#,
                r#"{"type":"single","resource":"gui/sprites/gone_src","sprite":"gone"}"#,
                r#"{"type":"single","resource":"gui/sprites/gone_src","sprite":"readded"}"#,
                r#"{"type":"single","resource":"gui/sprites/src_tex","sprite":"redir"}"#,
                r#"{"type":"single","resource":"gui/sprites/src_tex","sprite":"corrupt_over"}"#,
                r#"{"type":"single","resource":"gui/sprites/newer","sprite":"stale_meta"}"#,
                r#"{"type":"single","resource":"gui/sprites/src_tex","sprite":"minecraft:missingno"}"#,
                r#"{"type":"unstitch","resource":"gui/sheet","divisor_x":4,"divisor_y":2,"regions":[{"sprite":"crop","x":1.9,"y":1,"width":1,"height":1},{"sprite":"big_crop","x":0,"y":0,"width":2,"height":2},{"sprite":"oob","x":4,"y":0,"width":1,"height":1}]}"#,
                r#"{"type":"paletted_permutations","textures":["gui/pal_base"],"palette_key":"key","permutations":{"alt":"alt"}}"#,
                r#"{"type":"paletted_permutations","textures":["gui/pal_base"],"palette_key":"key","permutations":{"bad":"no"}}"#,
            ]),
        )];
        for (path, color) in [
            ("textures/gui/sprites/dir_spr.png", [1, 2, 3, 255]),
            ("textures/gui/sprites/gone_src.png", [9, 9, 9, 255]),
            ("textures/gui/sprites/src_tex.png", [10, 20, 30, 255]),
            ("textures/gui/sprites/newer.png", [40, 50, 60, 255]),
            ("textures/palettes/key.png", [10, 20, 30, 255]),
            ("textures/palettes/alt.png", [200, 100, 50, 128]),
            ("textures/unlisted_raw.png", [7, 8, 9, 255]),
        ] {
            base.push(file(path, solid_png(1, 1, color)));
        }
        for (path, bytes) in [
            ("textures/gui/sprites/dir_spr.png.mcmeta", r#"{"dir":true}"#),
            ("textures/gui/sprites/redir.png.mcmeta", r#"{"wrong":true}"#),
            ("textures/gui/sprites/newer.png.mcmeta", r#"{"stale":true}"#),
            ("textures/gui/sheet.png.mcmeta", r#"{"sheet":true}"#),
            ("textures/gui/pal_base.png.mcmeta", r#"{"pal":true}"#),
        ] {
            base.push(file(path, bytes.as_bytes().to_vec()));
        }
        base.push(file("textures/gui/sheet.png", encoded_rgba(4, 2, &sheet)));
        base.push(file(
            "textures/gui/pal_base.png",
            encoded_rgba(2, 1, &[10, 20, 30, 128, 1, 2, 3, 255]),
        ));
        let broken = PackContents {
            id: "broken".to_owned(),
            files: vec![file(
                "atlases/gui.json",
                br#"{"sources":[{"type":"no"}]}"#.to_vec(),
            )],
        };
        let top = PackContents {
            id: "top".to_owned(),
            files: vec![
                file(
                    "atlases/gui.json",
                    gui_json(&[
                        r#"{"type":"filter","pattern":{"path":"^(gone|readded)$"}}"#,
                        r#"{"type":"single","resource":"gui/sprites/dir_spr","sprite":"readded"}"#,
                        r#"{"type":"directory","source":"gui/extra","prefix":"extra/"}"#,
                        r#"{"type":"single","resource":"gui/sprites/bad_png","sprite":"corrupt_over"}"#,
                    ]),
                ),
                file(
                    "textures/gui/extra/badge.png",
                    encoded_rgba(2, 1, &[5, 6, 7, 255, 8, 9, 10, 255]),
                ),
                file(
                    "textures/gui/extra/badge.png.mcmeta",
                    br#"{"extra":true}"#.to_vec(),
                ),
                file("textures/gui/sprites/bad_png.png", b"not a png".to_vec()),
                file(
                    "textures/gui/sprites/src_tex.png.mcmeta",
                    br#"{"src":true}"#.to_vec(),
                ),
                file(
                    "textures/gui/sprites/newer.png",
                    solid_png(1, 1, [70, 80, 90, 255]),
                ),
            ],
        };
        let StackedFiles { files, diagnostics } = PackFiles::from_packs(base, vec![broken, top]);
        assert_eq!(diagnostics, []);
        ResourceSet::from(files)
    }

    type GuiSpriteResult = Result<AtlasSprite<'static>, SpriteError>;

    fn not_in_gui_atlas(id: &str) -> GuiSpriteResult {
        Err(SpriteError::NotInAtlas {
            id: id.to_owned(),
            atlas: "minecraft:gui".to_owned(),
        })
    }

    fn gui_sprite(
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        metadata: Option<(&str, &'static str, &'static [u8])>,
    ) -> GuiSpriteResult {
        Ok(AtlasSprite {
            image: RgbaImage {
                rgba,
                width,
                height,
            },
            metadata: metadata.map(|(path, pack, bytes)| SpriteMetadata {
                path: path.to_owned(),
                pack,
                bytes,
            }),
        })
    }

    fn expected_gui_sprites() -> Vec<(&'static str, GuiSpriteResult)> {
        let dir_spr = gui_sprite(
            1,
            1,
            vec![1, 2, 3, 255],
            Some((
                "minecraft/textures/gui/sprites/dir_spr.png",
                "vanilla",
                br#"{"dir":true}"#,
            )),
        );
        vec![
            ("dir_spr", dir_spr.clone()),
            (
                "redir",
                gui_sprite(
                    1,
                    1,
                    vec![10, 20, 30, 255],
                    Some((
                        "minecraft/textures/gui/sprites/src_tex.png",
                        "top",
                        br#"{"src":true}"#,
                    )),
                ),
            ),
            ("stale_meta", gui_sprite(1, 1, vec![70, 80, 90, 255], None)),
            ("gone", not_in_gui_atlas("minecraft:gone")),
            ("readded", dir_spr),
            (
                "extra/badge",
                gui_sprite(
                    2,
                    1,
                    vec![5, 6, 7, 255, 8, 9, 10, 255],
                    Some((
                        "minecraft/textures/gui/extra/badge.png",
                        "top",
                        br#"{"extra":true}"#,
                    )),
                ),
            ),
            ("crop", gui_sprite(1, 1, vec![40, 80, 10, 255], None)),
            (
                "gui/pal_base_alt",
                gui_sprite(2, 1, vec![200, 100, 50, 64, 1, 2, 3, 255], None),
            ),
            (
                "minecraft:missingno",
                not_in_gui_atlas("minecraft:missingno"),
            ),
            ("unlisted_raw", not_in_gui_atlas("minecraft:unlisted_raw")),
            (
                "oob",
                Err(SpriteError::RegionOutOfBounds {
                    id: "minecraft:oob".to_owned(),
                    path: "minecraft/textures/gui/sheet.png".to_owned(),
                    image: (4, 2),
                }),
            ),
            (
                "corrupt_over",
                Err(SpriteError::Pack(PackError::Image {
                    path: "minecraft/textures/gui/sprites/bad_png.png".to_owned(),
                    pack: "top".to_owned(),
                    error: RgbaImage::decode_png(b"not a png").unwrap_err(),
                })),
            ),
            (
                "gui/pal_base_bad",
                Err(SpriteError::BrokenPalette {
                    id: "minecraft:gui/pal_base_bad".to_owned(),
                }),
            ),
        ]
    }

    #[test]
    fn atlas_sources_sprite_applies_metadata_filters_limits_and_reserved_names() {
        let pack = gui_sprite_fixture();
        let mut notices = Vec::new();
        let mut atlas = AtlasSources::load(&pack, rl!("minecraft:gui"), &mut notices);
        assert_eq!(
            notices,
            [
                AtlasNotice::ReservedName {
                    atlas: "minecraft:gui".to_owned(),
                    pack: "vanilla".to_owned(),
                },
                AtlasNotice::BrokenPalette {
                    atlas: "minecraft:gui".to_owned(),
                    pack: "vanilla".to_owned(),
                    error: SpriteError::Pack(PackError::Missing {
                        path: "minecraft/textures/palettes/no.png".to_owned(),
                    }),
                },
                AtlasNotice::IgnoredFile {
                    atlas: "minecraft:gui".to_owned(),
                    pack: "broken".to_owned(),
                    reason: "sources[0]: unknown variant `no`, expected one of `minecraft:paletted_permutations`, `paletted_permutations`, `directory`, `minecraft:directory`, `minecraft:single`, `single`, `minecraft:unstitch`, `unstitch`, `filter`, `minecraft:filter`".to_owned(),
                },
            ]
        );
        for (name, expected) in expected_gui_sprites() {
            let mut query_notices = Vec::new();
            let got = atlas.sprite(
                &pack,
                ResourceLocation::read(name).unwrap(),
                16,
                &mut query_notices,
            );
            assert_eq!(got, expected, "{name}");
            assert_eq!(query_notices, [], "{name}");
        }
        let mut query_notices = Vec::new();
        let big_crop = atlas.sprite(
            &pack,
            ResourceLocation::read("big_crop").unwrap(),
            1,
            &mut query_notices,
        );
        assert_eq!(
            big_crop,
            Err(SpriteError::RegionTooLarge {
                id: "minecraft:big_crop".to_owned(),
                region: (2, 2),
                limit: 1,
            })
        );
        let big_perm = atlas.sprite(
            &pack,
            ResourceLocation::read("gui/pal_base_alt").unwrap(),
            1,
            &mut query_notices,
        );
        assert_eq!(
            big_perm,
            Err(SpriteError::Pack(PackError::Image {
                path: "minecraft/textures/gui/pal_base.png".to_owned(),
                pack: "vanilla".to_owned(),
                error: PngError::Size {
                    width: 2,
                    height: 1,
                    limit: 1,
                    texels: 1 << 26,
                },
            }))
        );
        assert_eq!(query_notices, []);
    }
}
