use std::collections::HashMap;
use std::mem;

use mcrs_minecraft_mesh_block::variant_pick::{PartSource, VariantPick};
use mcrs_minecraft_mesh_format::pass::Pass;

use mcrs_minecraft_model_file::block_state_file::{BlockStateFile, Selection, Variant};
use mcrs_minecraft_model_file::content_error::{ContentError, ContentErrorKind};
use mcrs_minecraft_model_file::face_bake::{self, ElementFace, VariantTransform};
use mcrs_minecraft_model_file::model_resolver::ModelResolver;
use mcrs_minecraft_model_file::property_table::PropertyTable;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_pack::pack_path;
use mcrs_minecraft_resource_set::atlas::{SpriteRegistry, sprite_or_missing};
use mcrs_minecraft_resource_set::bake_error::BakeError;
use mcrs_minecraft_resource_set::resource_set::ResourceSet;
use mcrs_minecraft_resource_set::sprite_error::SpriteError;

#[derive(Clone, Debug, PartialEq)]
pub struct BakedFace {
    pub face: ElementFace,
    pub sprite: usize,
    pub dye: Option<u8>,
    pub pass: Option<Pass>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BakedBlock {
    pub quads: Vec<BakedFace>,
    pub sprites: Vec<String>,
    pub ambient_occlusion: bool,
}

pub(crate) fn intern(sprites: &mut Vec<String>, id: &str) -> usize {
    if let Some(index) = sprites.iter().position(|sprite| sprite == id) {
        index
    } else {
        sprites.push(id.to_owned());
        sprites.len() - 1
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StateParts {
    pub source: PartSource,
    pub parts: Vec<Vec<Variant>>,
}

impl StateParts {
    fn missing() -> Self {
        Self {
            source: PartSource::Variants,
            parts: vec![vec![Variant::missing()]],
        }
    }

    #[must_use]
    pub fn pick(&self, properties: &PropertyTable, state: &[usize]) -> VariantPick {
        VariantPick {
            seed_offset: seed_offset(properties, state),
            source: self.source,
            weights: self
                .parts
                .iter()
                .map(|part| part.iter().map(|variant| variant.weight).collect())
                .collect(),
        }
    }
}

#[must_use]
fn seed_offset(properties: &PropertyTable, state: &[usize]) -> [i32; 3] {
    let has_values = |name: &str, values: [&str; 2]| {
        properties.index_of(name).is_some_and(|index| {
            properties.properties.get(index).is_some_and(|domain| {
                values
                    .iter()
                    .all(|value| domain.values.iter().any(|known| known == value))
            })
        })
    };
    let value = |name: &str| properties.value_of(state, name);
    if has_values("half", ["upper", "lower"]) {
        return match value("half") {
            Some("upper") => [0, -1, 0],
            _ => [0, 0, 0],
        };
    }
    if has_values("part", ["head", "foot"]) && value("part") == Some("foot") {
        return match value("facing") {
            Some("north") => [0, 0, -1],
            Some("south") => [0, 0, 1],
            Some("east") => [1, 0, 0],
            Some("west") => [-1, 0, 0],
            _ => [0, 0, 0],
        };
    }
    [0, 0, 0]
}

pub struct BlockModels<'a> {
    set: &'a ResourceSet,
    resolver: ModelResolver<'a>,
    block_states: HashMap<String, Vec<BlockStateFile>>,
    errors: Vec<ContentError>,
    lacking: Vec<SpriteError>,
}

impl<'a> BlockModels<'a> {
    #[must_use]
    pub fn new(set: &'a ResourceSet) -> Self {
        Self {
            set,
            resolver: ModelResolver::new(set.files()),
            block_states: HashMap::new(),
            errors: Vec::new(),
            lacking: Vec::new(),
        }
    }

    #[must_use]
    pub(crate) fn set(&self) -> &'a ResourceSet {
        self.set
    }

    pub(crate) fn intern_sprite(&mut self, sprites: &mut SpriteRegistry, id: &str) -> u16 {
        sprite_or_missing(sprites.intern(self.set, id), &mut self.lacking)
    }

    pub(crate) fn intern_block_entity(&mut self, sprites: &mut SpriteRegistry, id: &str) -> u16 {
        sprite_or_missing(sprites.intern_block_entity(self.set, id), &mut self.lacking)
    }

    pub(crate) fn take_lacking(&mut self) -> Vec<SpriteError> {
        mem::take(&mut self.lacking)
    }

    pub(crate) fn ambient_occlusion(&mut self, model: &str) -> bool {
        self.resolver.resolve(model).ambient_occlusion
    }

    #[must_use]
    pub fn finish(self) -> Vec<ContentError> {
        let mut errors = self.errors;
        errors.extend(self.resolver.finish());
        errors
    }

    pub fn parts(
        &mut self,
        block: &str,
        properties: &PropertyTable,
        state: &[usize],
    ) -> StateParts {
        let pack = self.resolver.pack();
        let files = self
            .block_states
            .entry(block.to_owned())
            .or_insert_with(|| {
                let location = match ResourceLocation::read(block) {
                    Ok(location) => location,
                    Err(error) => {
                        self.errors.push(ContentError {
                            path: block.to_owned(),
                            pack: None,
                            kind: ContentErrorKind::Location(error),
                        });
                        return Vec::new();
                    }
                };
                let path = pack_path(location, "blockstates", "json");
                let stack = pack.stack(&path);
                if stack.is_empty() {
                    self.errors.push(ContentError {
                        path,
                        pack: None,
                        kind: ContentErrorKind::NoBlockState,
                    });
                    return Vec::new();
                }
                let mut files = Vec::with_capacity(stack.len());
                for file in stack.iter().rev() {
                    let pack_id = pack.pack_id(file);
                    match BlockStateFile::parse(&file.bytes, properties) {
                        Ok(file) => {
                            self.errors.extend(file.content_errors(&path, pack_id));
                            files.push(file);
                        }
                        Err(error) => self.errors.push(ContentError {
                            path: path.clone(),
                            pack: Some(pack_id.to_owned()),
                            kind: ContentErrorKind::BlockState(error),
                        }),
                    }
                }
                files
            });
        if files.is_empty() {
            return StateParts::missing();
        }
        let selection = files
            .iter()
            .map(|file| file.select(state))
            .find(|selection| *selection != Selection::Missing)
            .unwrap_or(Selection::Missing);
        match selection {
            Selection::Variants(part) => StateParts {
                source: PartSource::Variants,
                parts: vec![part.to_vec()],
            },
            Selection::Multipart(parts) => StateParts {
                source: PartSource::Multipart,
                parts: parts.into_iter().map(<[Variant]>::to_vec).collect(),
            },
            Selection::Missing => {
                self.errors.push(ContentError {
                    path: block.to_owned(),
                    pack: None,
                    kind: ContentErrorKind::NoPart {
                        state: state.to_vec(),
                    },
                });
                StateParts::missing()
            }
        }
    }

    pub(crate) fn bake(&mut self, variants: &[&Variant]) -> Result<BakedBlock, BakeError> {
        let mut baked = BakedBlock::default();
        for (index, variant) in variants.iter().enumerate() {
            let model = self.resolver.resolve(&variant.model);
            if index == 0 {
                baked.ambient_occlusion = model.ambient_occlusion;
            }
            let faces = face_bake::bake_elements(&model.elements, VariantTransform::from(*variant))
                .map_err(|cause| BakeError::Face {
                    model: variant.model.clone(),
                    cause,
                })?;
            for face in faces {
                let texture = model.sprite(&face.texture);
                baked.quads.push(BakedFace {
                    sprite: intern(&mut baked.sprites, &texture.sprite),
                    dye: None,
                    pass: texture.force_translucent.then_some(Pass::Translucent),
                    face,
                });
            }
        }
        Ok(baked)
    }

    pub fn bake_state(
        &mut self,
        block: &str,
        properties: &PropertyTable,
        values: &[(&str, &str)],
        position: [i32; 3],
    ) -> Result<BakedBlock, BakeError> {
        let state = properties
            .state(values)
            .ok_or_else(|| BakeError::NotAState {
                state: format!("{block}{values:?}"),
            })?;
        let parts = self.parts(block, properties, &state);
        let chosen = parts.pick(properties, &state).chosen(position);
        let variants: Vec<&Variant> = parts
            .parts
            .iter()
            .zip(chosen)
            .filter_map(|(part, index)| part.get(index))
            .collect();
        self.bake(&variants)
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_model_file::block_state_file_error::BlockStateFileError;
    use mcrs_minecraft_model_file::property_table::PropertyDomain;
    use mcrs_minecraft_resource_pack::{PackContents, PackFiles};

    use super::*;

    #[test]
    fn a_state_uses_the_highest_file_that_matches_it() {
        const LOG: &str = "minecraft/blockstates/log.json";
        const LOWER: &str =
            r#"{"variants":{"axis=x":{"model":"low_x"},"axis=y":{"model":"low_y"}}}"#;
        let properties = PropertyTable {
            properties: vec![PropertyDomain {
                name: "axis".to_owned(),
                values: ["x", "y", "z"].map(str::to_owned).to_vec(),
            }],
        };
        let no_part = || ContentError {
            path: "minecraft:log".to_owned(),
            pack: None,
            kind: ContentErrorKind::NoPart { state: vec![2] },
        };
        let broken = |error| ContentError {
            path: LOG.to_owned(),
            pack: Some("above".to_owned()),
            kind: ContentErrorKind::BlockState(error),
        };
        const MISSING: &[&str] = &["minecraft:builtin/missing"];
        type Drawn = [&'static [&'static str]; 3];
        let cases: [(&str, Drawn, Vec<ContentError>); 6] = [
            (
                r#"{"variants":{"axis=x":{"model":"high_x"}}}"#,
                [&["minecraft:high_x"], &["minecraft:low_y"], MISSING],
                vec![no_part()],
            ),
            (
                r#"{"multipart":[{"when":{"axis":"z"},"apply":{"model":"high_z"}}]}"#,
                [&[], &[], &["minecraft:high_z"]],
                Vec::new(),
            ),
            (
                r#"{"multipart":[{"when":{"facing":"up"},"apply":{"model":"a"}}]}"#,
                [&["minecraft:low_x"], &["minecraft:low_y"], MISSING],
                vec![
                    broken(BlockStateFileError::UnknownProperty {
                        name: "facing".to_owned(),
                    }),
                    no_part(),
                ],
            ),
            (
                r#"{"multipart":[{"apply":{"model":"a"}},{"when":{"axis":"w"},"apply":{"model":"b"}}]}"#,
                [&["minecraft:low_x"], &["minecraft:low_y"], MISSING],
                vec![
                    broken(BlockStateFileError::UnknownValue {
                        name: "axis".to_owned(),
                        value: "w".to_owned(),
                    }),
                    no_part(),
                ],
            ),
            (
                r#"{"variants":{"facing=up":{"model":"a"},"axis=y":{"model":"high_y"}}}"#,
                [&["minecraft:low_x"], &["minecraft:high_y"], MISSING],
                vec![
                    broken(BlockStateFileError::VariantKey {
                        key: "facing=up".to_owned(),
                        cause: Box::new(BlockStateFileError::UnknownProperty {
                            name: "facing".to_owned(),
                        }),
                    }),
                    no_part(),
                ],
            ),
            (
                "{}",
                [&["minecraft:low_x"], &["minecraft:low_y"], MISSING],
                vec![broken(BlockStateFileError::NoParts), no_part()],
            ),
        ];
        for (upper, expected, errors) in cases {
            let file = |text: &str| vec![(format!("assets/{LOG}"), text.as_bytes().to_vec())];
            let above = PackContents {
                id: "above".to_owned(),
                files: file(upper),
            };
            let set = ResourceSet::from(PackFiles::from_packs(file(LOWER), vec![above]).files);
            let mut models = BlockModels::new(&set);
            let mut drawn = |state: usize| {
                let parts = models.parts("minecraft:log", &properties, &[state]);
                parts
                    .parts
                    .into_iter()
                    .flatten()
                    .map(|variant| variant.model)
                    .collect::<Vec<_>>()
            };
            assert_eq!([drawn(0), drawn(1), drawn(2)], expected, "{upper}");
            assert_eq!(models.finish(), errors, "{upper}");
        }
    }
}
