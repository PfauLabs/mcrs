use core::fmt;
use core::num::NonZero;
use std::collections::{BTreeMap, HashMap};

use bevy_math::{Rect, URect, UVec2};

use mcrs_minecraft_codec::ObjectOnly;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_resource_pack::{PackError, PackFiles, StackFile, pack_path};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer};

use crate::definition_error::DefinitionError;
use crate::font_error::FontError;
use crate::font_glyph::{Glyph, GlyphImage, ImageSource};
use crate::font_notice::FontNotice;
use crate::font_unihex::{InflatedFile, SizeOverride, Unihex};
use crate::unihex_error::UnihexError;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Toggle {
    #[default]
    Off,
    On,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FontOptions {
    pub uniform: Toggle,
    pub jp: Toggle,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Filter {
    uniform: Option<bool>,
    jp: Option<bool>,
}

impl Filter {
    pub(crate) fn passes(self, options: FontOptions) -> bool {
        let agrees = |wanted: Option<bool>, option: Toggle| {
            wanted.is_none_or(|wanted| wanted == (option == Toggle::On))
        };
        agrees(self.uniform, options.uniform) && agrees(self.jp, options.jp)
    }

    fn overridden_by(self, over: Self) -> Self {
        Self {
            uniform: over.uniform.or(self.uniform),
            jp: over.jp.or(self.jp),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Kind {
    Space(BTreeMap<char, f32>),
    Bitmap(BitmapPage),
    Unihex(Unihex),
}

#[derive(Clone, Debug)]
pub(crate) struct Source {
    pub(crate) filter: Filter,
    pub(crate) kind: Kind,
}

#[derive(Deserialize)]
struct Definition {
    providers: Vec<ObjectOnly<Provider>>,
}

impl Definition {
    fn check(&self) -> Result<(), DefinitionError> {
        self.providers
            .iter()
            .try_for_each(|ObjectOnly(provider)| match provider {
                Provider::Bitmap(spec) => spec.check(),
                Provider::Unihex(spec) => spec.check(),
                Provider::Ttf(spec) => spec.check(),
                Provider::Reference(_) | Provider::Space(_) => Ok(()),
            })
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Provider {
    Bitmap(BitmapSpec),
    Space(SpaceSpec),
    Unihex(UnihexSpec),
    Reference(ReferenceSpec),
    Ttf(TtfSpec),
}

const MAX_SHIFT: f32 = 512.0;

#[derive(Deserialize)]
struct TtfSpec {
    #[serde(default, rename = "filter")]
    _filter: Filter,
    file: ResourceLocationBuf,
    #[serde(default, rename = "size")]
    _size: f32,
    #[serde(default, rename = "oversample")]
    _oversample: f32,
    #[serde(default)]
    shift: [f32; 2],
    #[serde(default, rename = "skip", deserialize_with = "string_or_strings")]
    _skip: (),
}

impl TtfSpec {
    fn check(&self) -> Result<(), DefinitionError> {
        if self.shift.iter().all(|shift| shift.abs() <= MAX_SHIFT) {
            Ok(())
        } else {
            Err(DefinitionError::ShiftOutOfRange {
                file: self.file.to_string(),
            })
        }
    }
}

fn string_or_strings<'de, D: Deserializer<'de>>(deserializer: D) -> Result<(), D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Strings {
        One(String),
        Many(Vec<String>),
    }

    match Strings::deserialize(deserializer)? {
        Strings::One(text) => drop(text),
        Strings::Many(list) => drop(list),
    }
    Ok(())
}

#[derive(Deserialize)]
struct SpaceSpec {
    #[serde(default)]
    filter: Filter,
    advances: HashMap<CodePoint, f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CodePoint(pub(crate) char);

impl<'de> Deserialize<'de> for CodePoint {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        let mut chars = text.chars();
        match (chars.next(), chars.next()) {
            (Some(ch), None) => Ok(Self(ch)),
            _ => Err(D::Error::custom(format!("{text:?} is not one code point"))),
        }
    }
}

#[derive(Deserialize)]
struct ReferenceSpec {
    #[serde(default)]
    filter: Filter,
    id: ResourceLocationBuf,
}

#[derive(Deserialize)]
struct UnihexSizeOverride {
    from: CodePoint,
    to: CodePoint,
    left: i32,
    right: i32,
}

#[derive(Deserialize)]
struct UnihexSpec {
    #[serde(default)]
    filter: Filter,
    hex_file: ResourceLocationBuf,
    #[serde(default)]
    size_overrides: Vec<ObjectOnly<UnihexSizeOverride>>,
}

impl UnihexSpec {
    fn check(&self) -> Result<(), DefinitionError> {
        match self
            .size_overrides
            .iter()
            .find(|ObjectOnly(size)| size.from.0 >= size.to.0)
        {
            Some(ObjectOnly(size)) => Err(DefinitionError::UnorderedOverride {
                hex_file: self.hex_file.to_string(),
                from: size.from.0,
                to: size.to.0,
            }),
            None => Ok(()),
        }
    }

    fn overrides(&self) -> Vec<SizeOverride> {
        self.size_overrides
            .iter()
            .map(|ObjectOnly(size)| SizeOverride {
                from: size.from.0,
                to: size.to.0,
                left: size.left,
                right: size.right,
            })
            .collect()
    }
}

pub(crate) struct Loading<'a, F> {
    pack: &'a PackFiles,
    inflate: F,
    stack: Vec<String>,
    notices: Vec<FontNotice>,
}

impl<'a, E: fmt::Display, F: Fn(&[u8]) -> Result<Vec<InflatedFile>, E>> Loading<'a, F> {
    pub(crate) fn new(pack: &'a PackFiles, inflate: F) -> Self {
        Self {
            pack,
            inflate,
            stack: Vec::new(),
            notices: Vec::new(),
        }
    }

    pub(crate) fn into_notices(self) -> Vec<FontNotice> {
        self.notices
    }

    pub(crate) fn sources(&mut self, font: ResourceLocation<'_>) -> Result<Vec<Source>, FontError> {
        let id = font.to_string();
        if self.stack.contains(&id) {
            return Err(FontError::SelfReference { id });
        }
        let path = pack_path(font, "font", "json");
        let files = self.pack.stack(&path);
        if files.is_empty() {
            return Err(PackError::Missing { path }.into());
        }
        self.stack.push(id.clone());
        let sources = self.combined(&id, &path, files);
        self.stack.pop();
        sources
    }

    fn combined(
        &mut self,
        font: &str,
        path: &str,
        files: &[StackFile],
    ) -> Result<Vec<Source>, FontError> {
        let mut sources = Vec::new();
        for file in files.iter().rev() {
            let pack = self.pack.pack_id(file);
            let definition = match serde_json::from_slice::<ObjectOnly<Definition>>(&file.bytes)
                .map_err(|error| DefinitionError::Json {
                    reason: error.to_string(),
                })
                .and_then(|ObjectOnly(definition)| definition.check().map(|()| definition))
            {
                Ok(definition) => definition,
                Err(reason) => {
                    self.notices.push(FontNotice::IgnoredFile {
                        file: path.to_owned(),
                        pack: pack.to_owned(),
                        reason,
                    });
                    continue;
                }
            };
            match self.providers(font, path, file, definition.providers) {
                Ok(provided) => sources.extend(provided),
                Err(error) if file.is_base() => {
                    return Err(FontError::Definition {
                        font: font.to_owned(),
                        pack: pack.to_owned(),
                        error: Box::new(error),
                    });
                }
                Err(error) => self.notices.push(FontNotice::DefectiveDefinition {
                    font: font.to_owned(),
                    pack: pack.to_owned(),
                    error,
                }),
            }
        }
        Ok(sources)
    }

    fn providers(
        &mut self,
        font: &str,
        path: &str,
        file: &StackFile,
        providers: Vec<ObjectOnly<Provider>>,
    ) -> Result<Vec<Source>, FontError> {
        let pack = self.pack.pack_id(file);
        let mut sources = Vec::new();
        for ObjectOnly(provider) in providers {
            let (data_file, loaded) = match provider {
                Provider::Reference(reference) => {
                    match self.sources(reference.id.as_location()) {
                        Ok(named) => sources.extend(named.into_iter().map(|source| Source {
                            filter: source.filter.overridden_by(reference.filter),
                            ..source
                        })),
                        Err(error) if file.is_base() && self.is_hidden(&reference.id) => {
                            self.notices.push(FontNotice::HiddenReference {
                                font: font.to_owned(),
                                pack: pack.to_owned(),
                                error,
                            });
                        }
                        Err(error) => return Err(error),
                    }
                    continue;
                }
                Provider::Space(spec) => {
                    let advances = spec
                        .advances
                        .iter()
                        .map(|(key, advance)| (key.0, *advance))
                        .collect();
                    sources.push(Source {
                        filter: spec.filter,
                        kind: Kind::Space(advances),
                    });
                    continue;
                }
                Provider::Ttf(spec) => {
                    let data_file = data_path(&spec.file, "font/");
                    let read = self.pack.read(&data_file).map(|_| None);
                    (data_file, read.map_err(FontError::from))
                }
                Provider::Bitmap(spec) => {
                    let data_file = data_path(&spec.file, "textures/");
                    let source = self.bitmap(&spec, &data_file).map(|page| Source {
                        filter: spec.filter,
                        kind: Kind::Bitmap(page),
                    });
                    (data_file, source.map(Some))
                }
                Provider::Unihex(spec) => {
                    let data_file = data_path(&spec.hex_file, "");
                    let source = self.unihex(&spec, &data_file).map(|glyphs| Source {
                        filter: spec.filter,
                        kind: Kind::Unihex(glyphs),
                    });
                    (data_file, source.map(Some))
                }
            };
            match loaded {
                Ok(Some(source)) => sources.push(source),
                Ok(None) => self.notices.push(FontNotice::UnsupportedProvider {
                    file: path.to_owned(),
                    pack: pack.to_owned(),
                }),
                Err(error) => match self.pack.data_pack(&data_file) {
                    Some(data_pack) if data_pack.index > file.pack => {
                        self.notices.push(FontNotice::LostProvider {
                            font: font.to_owned(),
                            pack: pack.to_owned(),
                            data_pack: data_pack.id.to_owned(),
                            error,
                        });
                    }
                    _ => return Err(error),
                },
            }
        }
        Ok(sources)
    }

    fn is_hidden(&self, font: &ResourceLocationBuf) -> bool {
        let path = pack_path(font.as_location(), "font", "json");
        self.pack.stack(&path).is_empty() && self.pack.data_pack(&path).is_some()
    }

    fn bitmap(&self, spec: &BitmapSpec, texture: &str) -> Result<BitmapPage, FontError> {
        let image = self.pack.image(texture)?;
        BitmapPage::new(spec, image.rgba, image.width, image.height)
    }

    fn unihex(&self, spec: &UnihexSpec, archive: &str) -> Result<Unihex, FontError> {
        let unreadable = |error| FontError::Unihex {
            archive: archive.to_owned(),
            error,
        };
        let files = (self.inflate)(self.pack.read(archive)?).map_err(|reason| {
            unreadable(UnihexError::Inflate {
                reason: reason.to_string(),
            })
        })?;
        Unihex::new(&files, &spec.overrides()).map_err(unreadable)
    }
}

fn data_path(file: &ResourceLocationBuf, folder: &str) -> String {
    format!("{}/{folder}{}", file.namespace(), file.path())
}

const DEFAULT_HEIGHT: i32 = 8;
const BASELINE: i32 = 7;

#[derive(Deserialize)]
pub(crate) struct BitmapSpec {
    #[serde(default)]
    pub(crate) filter: Filter,
    pub(crate) file: ResourceLocationBuf,
    #[serde(default = "default_height")]
    height: i32,
    ascent: i32,
    chars: Vec<String>,
}

impl BitmapSpec {
    pub(crate) fn check(&self) -> Result<(), DefinitionError> {
        if self.ascent > self.height {
            return Err(DefinitionError::AscentAboveHeight {
                texture: self.file.to_string(),
                ascent: self.ascent,
                height: self.height,
            });
        }
        let columns = self.chars.first().map_or(0, |row| row.chars().count());
        if columns == 0 || self.chars.iter().any(|row| row.chars().count() != columns) {
            return Err(DefinitionError::UnevenRows {
                texture: self.file.to_string(),
            });
        }
        Ok(())
    }
}

fn default_height() -> i32 {
    DEFAULT_HEIGHT
}

#[derive(Clone, Copy, Debug)]
struct Cell {
    texels: URect,
    advance: f32,
}

#[derive(Clone, Debug)]
pub struct BitmapPage {
    pixels: Vec<u8>,
    width: NonZero<u32>,
    height: NonZero<u32>,
    scale: f32,
    top: f32,
    cells: BTreeMap<char, Cell>,
}

impl BitmapPage {
    pub(crate) fn new(
        spec: &BitmapSpec,
        pixels: Vec<u8>,
        width: u32,
        height: u32,
    ) -> Result<Self, FontError> {
        let columns = spec.chars.first().map_or(0, |row| row.chars().count()) as u32;
        let rows = spec.chars.len() as u32;
        let (cell_width, cell_height) = (width / columns, height / rows);
        let Some((page_width, page_height)) = NonZero::new(width)
            .zip(NonZero::new(height))
            .filter(|_| cell_width != 0 && cell_height != 0)
        else {
            return Err(FontError::Grid {
                texture: spec.file.to_string(),
            });
        };
        let scale = spec.height as f32 / cell_height as f32;
        let mut cells = BTreeMap::new();
        for (row, line) in spec.chars.iter().enumerate() {
            for (column, ch) in line.chars().enumerate() {
                if ch == '\0' {
                    continue;
                }
                let min = UVec2::new(column as u32 * cell_width, row as u32 * cell_height);
                let texels = URect::from_corners(min, min + UVec2::new(cell_width, cell_height));
                let ink = ink_width(&pixels, width, texels);
                let advance = (0.5 + ink as f32 * scale).trunc() + 1.0;
                cells.insert(ch, Cell { texels, advance });
            }
        }
        Ok(Self {
            pixels,
            width: page_width,
            height: page_height,
            scale,
            top: (BASELINE - spec.ascent) as f32,
            cells,
        })
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    pub fn size(&self) -> (NonZero<u32>, NonZero<u32>) {
        (self.width, self.height)
    }

    pub(crate) fn glyph(&self, source: usize, ch: char) -> Option<Glyph> {
        let cell = self.cells.get(&ch)?;
        let texels = cell.texels;
        Some(Glyph {
            advance: cell.advance,
            offset: 1.0,
            image: Some(GlyphImage {
                source: ImageSource::Bitmap {
                    source,
                    texels: Rect::new(
                        texels.min.x as f32,
                        texels.min.y as f32,
                        texels.max.x as f32,
                        texels.max.y as f32,
                    ),
                },
                left: 0.0,
                right: texels.width() as f32 * self.scale,
                top: self.top,
                bottom: self.top + texels.height() as f32 * self.scale,
            }),
        })
    }
}

fn ink_width(pixels: &[u8], width: u32, cell: URect) -> u32 {
    (0..cell.width())
        .rev()
        .find(|&x| {
            (0..cell.height()).any(|y| {
                let at = (cell.min.y + y) as usize * width as usize + (cell.min.x + x) as usize;
                pixels.get(at * 4 + 3).is_some_and(|alpha| *alpha != 0)
            })
        })
        .map_or(0, |x| x + 1)
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_datapack::VANILLA_PACK;
    use mcrs_minecraft_resource_pack::{PackContents, RgbaImage, StackedFiles};

    use super::*;
    use crate::font::DEFAULT_FONT;

    const DEFAULT: &str = "minecraft/font/default.json";
    const METADATA: &str = "pack.mcmeta";

    fn pack(default: &str) -> PackFiles {
        let mut pack = PackFiles::default();
        pack.add_file(DEFAULT, default.as_bytes().to_vec()).unwrap();
        pack
    }

    fn load(pack: &PackFiles) -> (Vec<Source>, Vec<FontNotice>) {
        let mut loading = Loading::new(pack, |_: &[u8]| {
            Ok::<_, core::convert::Infallible>(Vec::new())
        });
        let sources = loading.sources(DEFAULT_FONT).unwrap();
        (sources, loading.into_notices())
    }

    #[test]
    fn a_ttf_provider_is_skipped_and_the_other_providers_stay() {
        let mut pack = pack(
            r#"{"providers":[{"type":"ttf","file":"x.ttf","size":8,"oversample":4,"shift":[-512,512],"skip":["a","b"]},{"type":"space","advances":{"a":3}}]}"#,
        );
        pack.add_file("minecraft/font/x.ttf", Vec::new()).unwrap();
        let (sources, notices) = load(&pack);
        assert_eq!(sources.len(), 1);
        assert!(matches!(sources[0].kind, Kind::Space(_)));
        assert_eq!(
            notices,
            [FontNotice::UnsupportedProvider {
                file: DEFAULT.to_owned(),
                pack: VANILLA_PACK.to_owned(),
            }]
        );
    }

    #[test]
    fn a_file_with_an_invalid_provider_is_ignored_as_a_whole() {
        for definition in [
            r#"{"providers":[{"type":"space","advances":{"a":3}},{"type":"space","advances":"no"}]}"#,
            "not json",
            r#"{"providers":[{"type":"space","advances":{"a":3}},{"type":"minecraft:space","advances":{}}]}"#,
            r#"{"providers":[{"type":"space","advances":{"a":3}},{"advances":{}}]}"#,
            r#"{"providers":[{"type":"space","advances":{"a":3}},{"type":"ttf"}]}"#,
            r#"{"providers":[{"type":"ttf","file":"Minecraft:a.ttf"}]}"#,
            r#"{"providers":[{"type":"ttf","file":"a.ttf","shift":[1]}]}"#,
            r#"{"providers":[{"type":"ttf","file":"a.ttf","shift":[1,2,3]}]}"#,
            r#"{"providers":[{"type":"ttf","file":"a.ttf","shift":[513,0]}]}"#,
            r#"{"providers":[{"type":"ttf","file":"a.ttf","size":"11"}]}"#,
            r#"{"providers":[{"type":"ttf","file":"a.ttf","skip":1}]}"#,
            r#"{"providers":[{"type":"space","advances":{"ab":3}}]}"#,
            r#"{"providers":[{"type":"bitmap","file":"Minecraft:font/a.png","ascent":7,"chars":["a"]}]}"#,
            r#"{"providers":[{"type":"bitmap","file":"minecraft:font/ascii.png","height":8,"ascent":9,"chars":["a"]}]}"#,
            r#"{"providers":[{"type":"bitmap","file":"minecraft:font/ascii.png","ascent":7,"chars":["ab","c"]}]}"#,
            r#"{"providers":[{"type":"unihex","hex_file":"minecraft:font/unifont.zip","size_overrides":[{"from":"b","to":"a","left":0,"right":1}]}]}"#,
        ] {
            let (sources, notices) = load(&pack(definition));
            assert!(sources.is_empty(), "{definition}");
            assert!(
                matches!(
                    notices.as_slice(),
                    [FontNotice::IgnoredFile { file, .. }] if file == DEFAULT
                ),
                "{definition}: {notices:?}"
            );
        }
    }
    fn advances(pack: &PackFiles) -> (String, Vec<FontNotice>) {
        let (sources, notices) = load(pack);
        let advance = |ch| {
            sources.iter().find_map(|source| match &source.kind {
                Kind::Space(advances) => advances.get(&ch).copied(),
                Kind::Bitmap(_) | Kind::Unihex(_) => None,
            })
        };
        let text = ['A', 'B', 'C']
            .map(|ch| advance(ch).map_or("-".to_owned(), |advance| advance.to_string()))
            .join(" ");
        (text, notices)
    }

    const LOWER: &str = r#"{"providers":[{"type":"space","advances":{"A":10,"B":10,"C":10}}]}"#;
    const INCLUDED: &str = "minecraft/font/inc.json";

    type Files<'a> = &'a [(&'a str, &'a str)];
    type Case<'a> = (Files<'a>, Files<'a>, Files<'a>, &'a str, Vec<FontNotice>);

    fn missing(path: &str) -> FontError {
        FontError::from(PackError::Missing {
            path: path.to_owned(),
        })
    }

    fn defective(font: &str, error: FontError) -> FontNotice {
        FontNotice::DefectiveDefinition {
            font: font.to_owned(),
            pack: "pack1".to_owned(),
            error,
        }
    }

    fn check<'c>(cases: impl IntoIterator<Item = Case<'c>>) {
        for (base, pack1, pack2, expected, expected_notices) in cases {
            let [base, pack1, pack2] = [base, pack1, pack2].map(|files| {
                files
                    .iter()
                    .map(|(path, text)| {
                        let path = match *path {
                            METADATA => METADATA.to_owned(),
                            path => format!("assets/{path}"),
                        };
                        (path, text.as_bytes().to_vec())
                    })
                    .collect::<Vec<_>>()
            });
            let StackedFiles { files, diagnostics } = PackFiles::from_packs(
                base,
                [("pack1", pack1), ("pack2", pack2)]
                    .map(|(id, files)| PackContents {
                        id: id.to_owned(),
                        files,
                    })
                    .into(),
            );
            assert_eq!(diagnostics, []);
            assert_eq!(advances(&files), (expected.to_owned(), expected_notices));
        }
    }

    #[test]
    fn the_font_files_of_several_packs_combine() {
        let unreadable = |error| defective("minecraft:default", error);
        let cases: [Case<'_>; 7] = [
            (
                &[(DEFAULT, LOWER)],
                &[(
                    DEFAULT,
                    r#"{"providers":[{"type":"space","advances":{"A":20}},{"type":"space","advances":{"A":21,"B":21}}]}"#,
                )],
                &[],
                "20 21 10",
                Vec::new(),
            ),
            (
                &[(DEFAULT, LOWER)],
                &[(DEFAULT, r#"{"providers":[{"type":"space"}]}"#)],
                &[],
                "10 10 10",
                vec![FontNotice::IgnoredFile {
                    file: DEFAULT.to_owned(),
                    pack: "pack1".to_owned(),
                    reason: DefinitionError::Json {
                        reason: "providers[0]: missing field `advances`".to_owned(),
                    },
                }],
            ),
            (
                &[(DEFAULT, LOWER)],
                &[(
                    DEFAULT,
                    r#"{"providers":[{"type":"space","advances":{"A":20}},{"type":"bitmap","file":"font/no.png","ascent":7,"chars":["a"]}]}"#,
                )],
                &[],
                "10 10 10",
                vec![unreadable(missing("minecraft/textures/font/no.png"))],
            ),
            (
                &[(DEFAULT, LOWER)],
                &[(
                    DEFAULT,
                    r#"{"providers":[{"type":"space","advances":{"A":20}},{"type":"ttf","file":"no.ttf"}]}"#,
                )],
                &[],
                "10 10 10",
                vec![unreadable(missing("minecraft/font/no.ttf"))],
            ),
            (
                &[(DEFAULT, LOWER)],
                &[(DEFAULT, r#"{"providers":[{"type":"reference","id":"no"}]}"#)],
                &[],
                "10 10 10",
                vec![unreadable(missing("minecraft/font/no.json"))],
            ),
            (
                &[
                    (
                        DEFAULT,
                        r#"{"providers":[{"type":"reference","id":"inc"},{"type":"space","advances":{"A":10,"C":10}}]}"#,
                    ),
                    (
                        INCLUDED,
                        r#"{"providers":[{"type":"space","advances":{"B":5}}]}"#,
                    ),
                ],
                &[(
                    INCLUDED,
                    r#"{"providers":[{"type":"space","advances":{"C":30}}]}"#,
                )],
                &[],
                "10 5 30",
                Vec::new(),
            ),
            (
                &[(DEFAULT, LOWER)],
                &[(DEFAULT, r#"{"providers":[["space",{"A":20}]]}"#)],
                &[],
                "10 10 10",
                vec![FontNotice::IgnoredFile {
                    file: DEFAULT.to_owned(),
                    pack: "pack1".to_owned(),
                    reason: DefinitionError::Json {
                        reason: "providers[0]: expected an object"
                            .to_owned(),
                    },
                }],
            ),
        ];
        check(cases);
    }

    #[test]
    fn a_defective_data_file_removes_what_its_pack_can_change() {
        const ASCII: &str = "minecraft/textures/font/ascii.png";
        const BASE: (&str, &str) = (
            DEFAULT,
            r#"{"providers":[{"type":"reference","id":"inc"},{"type":"space","advances":{"A":10}}]}"#,
        );
        const TEXTURED: (&str, &str) = (
            INCLUDED,
            r#"{"providers":[{"type":"space","advances":{"B":5}},{"type":"bitmap","file":"font/ascii.png","ascent":7,"chars":["a"]},{"type":"space","advances":{"C":6}}]}"#,
        );
        const PLAIN: (&str, &str) = (INCLUDED, LOWER);
        const BROKEN: (&str, &str) = (ASCII, "no png");
        const CYCLE: (&str, &str) = (
            INCLUDED,
            r#"{"providers":[{"type":"space","advances":{"B":7}},{"type":"reference","id":"default"}]}"#,
        );
        let undecodable = |pack: &str| {
            FontError::from(PackError::Image {
                path: ASCII.to_owned(),
                pack: pack.to_owned(),
                error: RgbaImage::decode_png(b"no png").unwrap_err(),
            })
        };
        let lost = |pack: &str, data_pack: &str, error| FontNotice::LostProvider {
            font: "minecraft:inc".to_owned(),
            pack: pack.to_owned(),
            data_pack: data_pack.to_owned(),
            error,
        };
        let ignored = |error| defective("minecraft:inc", error);
        let hidden = FontNotice::HiddenReference {
            font: "minecraft:default".to_owned(),
            pack: VANILLA_PACK.to_owned(),
            error: missing(INCLUDED),
        };
        let cycle = FontError::SelfReference {
            id: "minecraft:default".to_owned(),
        };
        let major = mcrs_minecraft_core::VERSION.pack_version.resource_major;
        let [hide_texture, hide_font] = ["^textures/", "^font/inc"].map(|path| {
            format!(
                r#"{{"pack":{{"description":"x","min_format":{major},"max_format":{major}}},"filter":{{"block":[{{"path":"{path}"}}]}}}}"#
            )
        });
        let (no_texture, no_font) = ((METADATA, &*hide_texture), (METADATA, &*hide_font));
        let from_1 = vec![lost("vanilla", "pack1", undecodable("pack1"))];
        let from_filter = vec![lost("vanilla", "pack1", missing(ASCII))];
        let from_2 = vec![lost("pack1", "pack2", undecodable("pack2"))];
        let own = vec![ignored(undecodable("pack1"))];
        let absent = vec![ignored(missing(ASCII))];
        let cases: [Case<'_>; 7] = [
            (&[BASE, TEXTURED], &[BROKEN], &[], "10 5 6", from_1),
            (
                &[BASE, TEXTURED, BROKEN],
                &[no_texture],
                &[],
                "10 5 6",
                from_filter,
            ),
            (&[BASE, PLAIN], &[TEXTURED], &[BROKEN], "10 5 6", from_2),
            (&[BASE, PLAIN], &[TEXTURED, BROKEN], &[], "10 10 10", own),
            (&[BASE, PLAIN], &[TEXTURED], &[], "10 10 10", absent),
            (&[BASE, PLAIN], &[no_font], &[], "10 - -", vec![hidden]),
            (
                &[BASE, PLAIN],
                &[CYCLE],
                &[],
                "10 10 10",
                vec![ignored(cycle)],
            ),
        ];
        check(cases);
    }

    #[test]
    fn an_unreadable_provider_of_the_base_pack_fails_the_font() {
        let pack = pack(
            r#"{"providers":[{"type":"bitmap","file":"font/no.png","ascent":7,"chars":["a"]}]}"#,
        );
        let mut loading = Loading::new(&pack, |_: &[u8]| {
            Ok::<_, core::convert::Infallible>(Vec::new())
        });
        assert_eq!(
            loading.sources(DEFAULT_FONT).unwrap_err(),
            FontError::Definition {
                font: "minecraft:default".to_owned(),
                pack: VANILLA_PACK.to_owned(),
                error: Box::new(
                    PackError::Missing {
                        path: "minecraft/textures/font/no.png".to_owned()
                    }
                    .into()
                ),
            }
        );
    }
}
