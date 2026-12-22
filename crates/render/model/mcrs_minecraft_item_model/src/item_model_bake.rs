use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use std::collections::HashMap;

use std::f32::consts::PI;

use bevy::math::{DVec3, EulerRot, Mat3, Mat4, Quat, Vec3};
use bevy::prelude::Resource;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_registries::Registries;

use crate::case_links::{CaseLinks, PendingCase, PendingCondition};
use crate::component_case::Link;
use crate::item_model_asset::{
    ClientItem, ComponentKind, ComponentMatches, ComponentSwitch, ConditionProperty, RangeProperty,
    SelectSwitch, SpecialModel, TintSource, UnbakedItemModel,
};
use crate::item_model_error::{ItemBakeError, ItemProblem, ItemProblemCause, ModelBakeError};
use crate::item_model_generator;
use crate::item_model_transform::compose;
use crate::model_id::ModelId;
use mcrs_minecraft_model_file::content_error::ContentError;
use mcrs_minecraft_model_file::face_bake::{self, VariantTransform};
use mcrs_minecraft_model_file::model_file::{
    DisplayContext, DisplayTransform, FaceEntry, GuiLight,
};
use mcrs_minecraft_model_file::model_resolver::{MergedModel, ModelResolver};
use mcrs_minecraft_resource_set::atlas::{MISSING_SPRITE_INDEX, SpriteRegistry, sprite_or_missing};
use mcrs_minecraft_resource_set::colormap::{Colormap, ColormapKind};
use mcrs_minecraft_resource_set::resource_set::ResourceSet;
use mcrs_minecraft_resource_set::sprite_atlas::MISSING_SPRITE;
use mcrs_minecraft_resource_set::sprite_error::SpriteError;

use crate::item_quad::{ItemQuad, element_quads, plain_element};

#[derive(Debug, Clone)]
pub struct BakedItemModel {
    pub quads: Vec<ItemQuad>,
    pub(crate) display: [DisplayTransform; DisplayContext::ALL.len()],
    pub gui_light: GuiLight,
}

impl BakedItemModel {
    #[must_use]
    pub fn display_matrix(&self, context: DisplayContext) -> Mat4 {
        let display = self
            .display
            .get(context.index())
            .copied()
            .unwrap_or(DisplayTransform::IDENTITY);
        let radians = display.rotation_deg * (PI / 180.0);
        Mat4::from_translation(display.translation)
            * Mat4::from_quat(Quat::from_euler(
                EulerRot::XYZ,
                radians.x,
                radians.y,
                radians.z,
            ))
            * Mat4::from_scale(display.scale)
            * Mat4::from_translation(Vec3::splat(-0.5))
    }
}

#[derive(Debug, Clone)]
pub enum BakedNode {
    Empty,
    Model {
        model: ModelId,
        tints: Vec<TintSource>,
    },
    Composite(Vec<BakedNode>),
    Condition {
        property: ConditionProperty,
        on_true: Box<BakedNode>,
        on_false: Box<BakedNode>,
    },
    Select {
        switch: SelectSwitch,
        cases: Vec<BakedNode>,
        fallback: Box<BakedNode>,
    },
    RangeDispatch {
        property: RangeProperty,
        scale: f32,
        thresholds: Vec<f32>,
        models: Vec<BakedNode>,
        fallback: Box<BakedNode>,
    },
    Special {
        model: SpecialModel,
        properties: ModelId,
        transform: Mat4,
    },
    BundleSelectedItem,
}

impl BakedNode {
    pub fn range_index(thresholds: &[f32], value: f32) -> Option<usize> {
        if value.is_nan() {
            return None;
        }
        thresholds
            .partition_point(|threshold| *threshold <= value)
            .checked_sub(1)
    }
}

#[derive(Resource, Clone)]
pub struct ItemModels {
    pub by_id: hashbrown::HashMap<ResourceLocationBuf, BakedNode>,
    pub missing: BakedNode,
    pub grass_colormap: Option<Colormap>,
    models: Vec<BakedItemModel>,
    pending: Vec<PendingCase>,
    conditions: Vec<PendingCondition>,
}

impl ItemModels {
    #[must_use]
    pub fn link(&self, names: &impl NameLookup, registries: &Registries) -> CaseLinks {
        CaseLinks::read(&self.pending, &self.conditions, names, registries)
    }

    #[must_use]
    pub fn model(&self, id: ModelId) -> Option<&BakedItemModel> {
        self.models.get(id.index()?)
    }

    pub fn models(&self) -> impl Iterator<Item = (ModelId, &BakedItemModel)> {
        (0..).map(ModelId).zip(&self.models)
    }

    pub fn get(&self, id: &str) -> &BakedNode {
        ResourceLocation::read(id)
            .ok()
            .and_then(|id| self.by_id.get(&id))
            .unwrap_or(&self.missing)
    }
}

struct Baker<'a> {
    pack: &'a ResourceSet,
    resolver: ModelResolver<'a>,
    sprites: &'a mut SpriteRegistry,
    ids: HashMap<String, ModelId>,
    folded: HashMap<FoldKey, ModelId>,
    models: Vec<BakedItemModel>,
    missing: ModelId,
    pending: Vec<PendingCase>,
    conditions: Vec<PendingCondition>,
    lacking: HashMap<ModelId, Vec<SpriteError>>,
    item_lacks: Vec<SpriteError>,
}

pub struct BakedItems {
    pub models: ItemModels,
    pub problems: Vec<ItemProblem>,
    pub content_errors: Vec<ContentError>,
    pub colormap_errors: Vec<SpriteError>,
}

pub fn bake_all(
    pack: &ResourceSet,
    sprites: &mut SpriteRegistry,
) -> Result<BakedItems, ItemBakeError> {
    let mut colormap_errors = Vec::new();
    let grass_colormap = Colormap::load(pack, ColormapKind::Grass, &mut colormap_errors);
    let missing = missing_model(sprites).map_err(ItemBakeError::Missing)?;
    let mut baker = Baker {
        pack,
        resolver: ModelResolver::new(pack.files()),
        sprites,
        ids: HashMap::new(),
        folded: HashMap::new(),
        models: vec![missing],
        missing: ModelId(0),
        pending: Vec::new(),
        conditions: Vec::new(),
        lacking: HashMap::new(),
        item_lacks: Vec::new(),
    };
    let mut by_id = hashbrown::HashMap::new();
    let mut problems = Vec::new();
    for (id, bytes) in pack.entries("items", "json") {
        match baker.item(&id, bytes) {
            Ok((location, root)) => {
                by_id.insert(location, root);
            }
            Err(cause) => problems.push(ItemProblem {
                id: id.clone(),
                cause,
            }),
        }
        problems.extend(baker.item_lacks.drain(..).map(|error| ItemProblem {
            id: id.clone(),
            cause: ItemProblemCause::Texture(error),
        }));
    }
    let models = ItemModels {
        by_id,
        grass_colormap: Some(grass_colormap),
        missing: BakedNode::Model {
            model: baker.missing,
            tints: Vec::new(),
        },
        models: baker.models,
        pending: baker.pending,
        conditions: baker.conditions,
    };
    Ok(BakedItems {
        models,
        problems,
        content_errors: baker.resolver.finish(),
        colormap_errors,
    })
}

impl Baker<'_> {
    fn item(
        &mut self,
        id: &str,
        bytes: &[u8],
    ) -> Result<(ResourceLocationBuf, BakedNode), ItemProblemCause> {
        let location = ResourceLocationBuf::read(id).map_err(ItemProblemCause::InvalidId)?;
        let item = ClientItem::parse(bytes).map_err(ItemProblemCause::File)?;
        match self.node(&item.model, Mat4::IDENTITY) {
            Ok(root) => Ok((location, root)),
            Err(error) => {
                self.item_lacks.clear();
                Err(ItemProblemCause::Model(error))
            }
        }
    }

    fn node(
        &mut self,
        unbaked: &UnbakedItemModel,
        parent: Mat4,
    ) -> Result<BakedNode, ModelBakeError> {
        Ok(match unbaked {
            UnbakedItemModel::Empty => BakedNode::Empty,
            UnbakedItemModel::BundleSelectedItem => BakedNode::BundleSelectedItem,
            UnbakedItemModel::Model {
                model,
                transformation,
                tints,
            } => BakedNode::Model {
                model: self.model(model.as_str()).and_then(|plain| {
                    self.layer(plain, compose(parent, transformation.as_ref()))
                })?,
                tints: tints.clone(),
            },
            UnbakedItemModel::Composite {
                models,
                transformation,
            } => {
                let transform = compose(parent, transformation.as_ref());
                let mut children = models
                    .iter()
                    .map(|child| self.node(child, transform))
                    .collect::<Result<Vec<_>, _>>()?;
                match children.len() {
                    0 => BakedNode::Empty,
                    1 => children.pop().unwrap_or(BakedNode::Empty),
                    _ => BakedNode::Composite(children),
                }
            }
            UnbakedItemModel::Condition {
                transformation,
                property,
                on_true,
                on_false,
            } => {
                let transform = compose(parent, transformation.as_ref());
                let mut property = property.clone();
                if let ConditionProperty::Component(matches) = &mut property {
                    self.assign_condition(matches);
                }
                BakedNode::Condition {
                    property,
                    on_true: Box::new(self.node(on_true, transform)?),
                    on_false: Box::new(self.node(on_false, transform)?),
                }
            }
            UnbakedItemModel::Select {
                transformation,
                switch,
                fallback,
            } => {
                let transform = compose(parent, transformation.as_ref());
                let cases = switch
                    .case_models()
                    .into_iter()
                    .map(|model| self.node(model, transform))
                    .collect::<Result<Vec<_>, _>>()?;
                let mut switch = switch.clone();
                if let SelectSwitch::Component(component) = &mut switch {
                    self.assign_slots(component);
                }
                BakedNode::Select {
                    switch,
                    cases,
                    fallback: Box::new(self.fallback(fallback.as_deref(), transform)?),
                }
            }
            UnbakedItemModel::RangeDispatch {
                transformation,
                property,
                scale,
                entries,
                fallback,
            } => {
                let transform = compose(parent, transformation.as_ref());
                let mut sorted: Vec<&_> = entries.iter().collect();
                sorted.sort_by(|a, b| a.threshold.total_cmp(&b.threshold));
                BakedNode::RangeDispatch {
                    property: property.clone(),
                    scale: *scale,
                    thresholds: sorted.iter().map(|entry| entry.threshold).collect(),
                    models: sorted
                        .iter()
                        .map(|entry| self.node(&entry.model, transform))
                        .collect::<Result<Vec<_>, _>>()?,
                    fallback: Box::new(self.fallback(fallback.as_deref(), transform)?),
                }
            }
            UnbakedItemModel::Special {
                base,
                model,
                transformation,
            } => self.special(
                base.as_str(),
                model,
                compose(parent, transformation.as_ref()),
            )?,
        })
    }

    fn assign_condition(&mut self, matches: &mut ComponentMatches) {
        if let ComponentKind::Predicate(kind) = matches.kind {
            matches.slot = u32::try_from(self.conditions.len()).ok();
            self.conditions.push(PendingCondition {
                kind,
                saved: matches.saved.clone(),
            });
        }
    }

    fn assign_slots(&mut self, switch: &mut ComponentSwitch) {
        for case in switch.cases.iter_mut().flat_map(|case| &mut case.when) {
            if case.link == Link::Pending {
                let slot = u32::try_from(self.pending.len()).unwrap_or(u32::MAX);
                self.pending.push(PendingCase {
                    component: switch.component,
                    saved: case.saved.clone(),
                });
                case.link = Link::Slot(slot);
            }
        }
    }

    fn special(
        &mut self,
        base: &str,
        model: &SpecialModel,
        transform: Mat4,
    ) -> Result<BakedNode, ModelBakeError> {
        let base = self.model(base)?;
        let (display, gui_light) = base
            .index()
            .and_then(|index| self.models.get(index))
            .map(|baked| (baked.display, baked.gui_light))
            .ok_or(ModelBakeError::NotBaked(base))?;
        Ok(BakedNode::Special {
            model: model.clone(),
            properties: self.push(BakedItemModel {
                quads: Vec::new(),
                display,
                gui_light,
            })?,
            transform,
        })
    }

    fn fallback(
        &mut self,
        fallback: Option<&UnbakedItemModel>,
        transform: Mat4,
    ) -> Result<BakedNode, ModelBakeError> {
        match fallback {
            Some(fallback) => self.node(fallback, transform),
            None => Ok(BakedNode::Model {
                model: self.layer(self.missing, transform)?,
                tints: Vec::new(),
            }),
        }
    }

    fn model(&mut self, id: &str) -> Result<ModelId, ModelBakeError> {
        let model = if let Some(model) = self.ids.get(id) {
            *model
        } else {
            let pack = self.pack;
            let resolved = self.resolver.resolve(id);
            let mut lacking = Vec::new();
            let baked = bake_model(pack, self.sprites, resolved, &mut lacking)?;
            let model = self.push(baked)?;
            self.ids.insert(id.to_string(), model);
            self.lacking.insert(model, lacking);
            model
        };
        for error in self.lacking.get(&model).into_iter().flatten() {
            if !self.item_lacks.contains(error) {
                self.item_lacks.push(error.clone());
            }
        }
        Ok(model)
    }

    fn layer(&mut self, plain: ModelId, transform: Mat4) -> Result<ModelId, ModelBakeError> {
        if transform == Mat4::IDENTITY {
            return Ok(plain);
        }
        let key = FoldKey {
            model: plain,
            transform: transform.to_cols_array().map(f32::to_bits),
        };
        if let Some(model) = self.folded.get(&key) {
            return Ok(*model);
        }
        let folded = plain
            .index()
            .and_then(|index| self.models.get(index))
            .map(|model| transformed(model, transform))
            .ok_or(ModelBakeError::NotBaked(plain))?;
        let model = self.push(folded)?;
        self.folded.insert(key, model);
        Ok(model)
    }

    fn push(&mut self, model: BakedItemModel) -> Result<ModelId, ModelBakeError> {
        let id = u32::try_from(self.models.len()).map_err(|_| ModelBakeError::TooManyModels)?;
        self.models.push(model);
        Ok(ModelId(id))
    }
}

#[derive(PartialEq, Eq, Hash)]
struct FoldKey {
    model: ModelId,
    transform: [u32; 16],
}

fn transformed(model: &BakedItemModel, transform: Mat4) -> BakedItemModel {
    let normals = Mat3::from_mat4(transform).inverse().transpose();
    let mirrored = transform.determinant() < 0.0;
    BakedItemModel {
        quads: model
            .quads
            .iter()
            .map(|quad| {
                let normal = normals * quad.normal;
                let mut positions = quad
                    .positions
                    .map(|position| transform.transform_point3(position));
                let mut uvs = quad.uvs;
                if mirrored {
                    positions.reverse();
                    uvs.reverse();
                }
                ItemQuad {
                    positions,
                    uvs,
                    dir: nearest_direction(normal).unwrap_or(quad.dir),
                    normal: normal.normalize_or(quad.normal),
                    ..quad.clone()
                }
            })
            .collect(),
        display: model.display,
        gui_light: model.gui_light,
    }
}

fn nearest_direction(normal: Vec3) -> Option<Direction> {
    if !normal.is_finite() || normal == Vec3::ZERO {
        return None;
    }
    Direction::ALL.into_iter().max_by(|a, b| {
        normal
            .dot(a.normal().as_vec3())
            .total_cmp(&normal.dot(b.normal().as_vec3()))
    })
}

fn bake_model(
    pack: &ResourceSet,
    sprites: &mut SpriteRegistry,
    model: &MergedModel,
    lacking: &mut Vec<SpriteError>,
) -> Result<BakedItemModel, ModelBakeError> {
    let mut quads = Vec::new();
    if model.generated {
        for layer in 0..5u32 {
            let Some(texture) = model.textures.get(&format!("layer{layer}")) else {
                break;
            };
            let sprite = sprite_or_missing(sprites.intern(pack, &texture.sprite), lacking);
            let side = sprites
                .side(sprite)
                .ok_or_else(|| ModelBakeError::NoTextureArray(texture.sprite.clone()))?;
            let frames = sprites.frames(sprite);
            quads.extend(item_model_generator::extrude(
                sprite,
                sprites.atlas(sprite),
                side,
                &frames,
                layer,
            )?);
        }
    } else {
        for face in face_bake::bake_elements(&model.elements, VariantTransform::default())? {
            let texture = model.sprite(&face.texture);
            let sprite = sprite_or_missing(sprites.intern(pack, &texture.sprite), lacking);
            quads.push(ItemQuad {
                positions: face.positions,
                uvs: face.uvs,
                dir: face.direction,
                normal: face.direction.normal().as_vec3(),
                sprite,
                atlas: sprites.atlas(sprite),
                tint: face.tint,
            });
        }
    }
    Ok(BakedItemModel {
        quads,
        display: DisplayContext::ALL
            .map(|context| model.display(context).unwrap_or(DisplayTransform::IDENTITY)),
        gui_light: model.gui_light,
    })
}

fn missing_model(sprites: &SpriteRegistry) -> Result<BakedItemModel, ModelBakeError> {
    let face = FaceEntry {
        texture: MISSING_SPRITE.to_string(),
        uv: None,
        cullface: None,
        rotation: 0,
        tint: None,
    };
    let element = plain_element(
        DVec3::ZERO,
        DVec3::splat(16.0),
        std::array::from_fn(|_| Some(face.clone())),
    );
    Ok(BakedItemModel {
        quads: element_quads(
            element,
            MISSING_SPRITE_INDEX,
            sprites.atlas(MISSING_SPRITE_INDEX),
        )?,
        display: [DisplayTransform::IDENTITY; DisplayContext::ALL.len()],
        gui_light: GuiLight::Side,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_resource_set::sprite_atlas::SpriteAtlas;
    use mcrs_minecraft_resource_set::sprite_atlas::SpriteLimits;

    #[test]
    fn an_id_out_of_range_names_no_model() {
        let models = ItemModels {
            by_id: hashbrown::HashMap::new(),
            missing: BakedNode::Empty,
            grass_colormap: None,
            models: Vec::new(),
            pending: Vec::new(),
            conditions: Vec::new(),
        };
        assert!(models.model(ModelId(0)).is_none());
        assert!(models.model(ModelId(u32::MAX)).is_none());
    }

    #[test]
    fn a_folded_face_turns_and_mirrors_with_its_transform() {
        let model = BakedItemModel {
            quads: vec![ItemQuad {
                positions: [Vec3::ZERO, Vec3::Y, Vec3::new(1.0, 1.0, 0.0), Vec3::X],
                uvs: [[0.0; 2]; 4],
                dir: Direction::North,
                normal: Direction::North.normal().as_vec3(),
                sprite: 0,
                atlas: SpriteAtlas::Block,
                tint: None,
            }],
            display: [DisplayTransform::IDENTITY; DisplayContext::ALL.len()],
            gui_light: GuiLight::Side,
        };
        let cases = [
            (
                Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2),
                Direction::West,
                Vec3::NEG_X,
            ),
            (
                Mat4::from_rotation_y(30f32.to_radians()),
                Direction::North,
                Vec3::new(-0.5, 0.0, -(3f32.sqrt() / 2.0)),
            ),
            (
                Mat4::from_scale(Vec3::new(2.0, -1.0, -1.0)),
                Direction::South,
                Vec3::Z,
            ),
            (
                Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0)),
                Direction::North,
                Vec3::NEG_Z,
            ),
            (
                Mat4::from_translation(Vec3::ONE),
                Direction::North,
                Vec3::NEG_Z,
            ),
        ];
        for (transform, dir, normal) in cases {
            let quad = &transformed(&model, transform).quads[0];
            assert_eq!(quad.dir, dir);
            assert!(
                quad.normal.abs_diff_eq(normal, 1e-6),
                "{transform:?} turns the north normal to {normal}, not {}",
                quad.normal
            );
            let [first, second, _, last] = quad.positions;
            let winding = (second - first).cross(last - first);
            assert!(
                winding.dot(normal) > 0.0,
                "{transform:?} keeps the vertex winding facing {normal}"
            );
        }
    }

    mod jar {
        use super::*;

        #[test]
        fn every_item_of_the_corpus_bakes() {
            let pack = ResourceSet::corpus().unwrap();
            let mut sprites = SpriteRegistry::default();
            sprites.load_atlases(pack, SpriteLimits::default());
            let BakedItems {
                models,
                problems,
                content_errors,
                colormap_errors,
            } = bake_all(pack, &mut sprites).unwrap();
            assert_eq!(colormap_errors, []);
            assert_eq!(sprites.take_notices(), []);
            assert!(problems.is_empty(), "{problems:?}");
            assert_eq!(content_errors, []);
            assert_eq!(
                models.by_id.len(),
                ResourceSet::corpus()
                    .unwrap()
                    .entries("items", "json")
                    .count()
            );
            a_generated_item_is_extruded_and_front_lit(&models);
            an_unknown_id_is_the_missing_cube_without_display_transforms(&models);
            range_entries_are_sorted_and_looked_up_by_last_threshold_at_or_below(&models);
            a_composite_of_one_collapses_and_a_special_keeps_only_its_display(&models);
            a_bed_foot_layer_carries_its_offset_in_the_vertices(&models);
            display_matrix_keeps_ground_distinct_from_gui(&models);
        }

        #[test]
        fn a_model_with_one_transform_is_baked_once_and_identity_reuses_the_plain_model() {
            let pack = ResourceSet::corpus().unwrap();
            let mut sprites = SpriteRegistry::default();
            sprites.load_atlases(pack, SpriteLimits::default());
            let mut baker = Baker {
                pack,
                resolver: ModelResolver::new(pack.files()),
                sprites: &mut sprites,
                ids: HashMap::new(),
                folded: HashMap::new(),
                models: vec![missing_model(&SpriteRegistry::default()).unwrap()],
                missing: ModelId(0),
                pending: Vec::new(),
                conditions: Vec::new(),
                lacking: HashMap::new(),
                item_lacks: Vec::new(),
            };
            let stick = baker.model("minecraft:item/stick").unwrap();
            let offset = Mat4::from_translation(Vec3::Z);
            let plain = baker.layer(stick, Mat4::IDENTITY).unwrap();
            let moved = baker.layer(stick, offset).unwrap();
            assert_eq!(baker.model("minecraft:item/stick").unwrap(), plain);
            assert_eq!(baker.layer(stick, offset).unwrap(), moved);
            assert_ne!(moved, plain);
            assert_ne!(
                baker.layer(stick, Mat4::from_translation(Vec3::X)).unwrap(),
                moved
            );
            assert_eq!(baker.models.len(), 4);
        }
    }

    fn a_generated_item_is_extruded_and_front_lit(models: &ItemModels) {
        let BakedNode::Model { model, .. } = models.get("minecraft:stick") else {
            panic!("stick is a plain model");
        };
        let model = models.model(*model).unwrap();
        assert_eq!(model.gui_light, GuiLight::Front);
        assert!(model.quads.len() > 2);
        assert!(model.quads.iter().all(|q| q.tint == Some(0)));
        assert_eq!(
            model.display.get(DisplayContext::Gui.index()).copied(),
            Some(DisplayTransform::IDENTITY)
        );
    }

    fn an_unknown_id_is_the_missing_cube_without_display_transforms(models: &ItemModels) {
        let BakedNode::Model { model, .. } = models.get("minecraft:no_such_item") else {
            panic!("missing is a plain model");
        };
        let model = models.model(*model).unwrap();
        assert_eq!(model.quads.len(), 6);
        assert_eq!(model.display, [DisplayTransform::IDENTITY; 9]);
        assert_eq!(model.gui_light, GuiLight::Side);
    }

    fn range_entries_are_sorted_and_looked_up_by_last_threshold_at_or_below(models: &ItemModels) {
        let BakedNode::Condition { on_true, .. } = models.get("minecraft:bow") else {
            panic!("bow switches on using_item");
        };
        let BakedNode::RangeDispatch {
            thresholds,
            models: entries,
            ..
        } = on_true.as_ref()
        else {
            panic!("a used bow dispatches on pull");
        };
        assert!(thresholds.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(thresholds.len(), entries.len());
        assert_eq!(BakedNode::range_index(&[0.0, 0.5, 0.9], -0.1), None);
        assert_eq!(BakedNode::range_index(&[0.0, 0.5, 0.9], 0.5), Some(1));
        assert_eq!(BakedNode::range_index(&[0.0, 0.5, 0.9], 2.0), Some(2));
        assert_eq!(BakedNode::range_index(&[0.0, 0.5, 0.9], f32::NAN), None);
    }

    fn a_bed_foot_layer_carries_its_offset_in_the_vertices(models: &ItemModels) {
        let BakedNode::Composite(layers) = models.get("minecraft:red_bed") else {
            panic!("a bed is two layers");
        };
        let bounds: Vec<(Vec3, Vec3)> = layers
            .iter()
            .map(|layer| {
                let BakedNode::Model { model, .. } = layer else {
                    panic!("a bed layer is a plain model");
                };
                let positions = models.model(*model).unwrap().quads.iter();
                let positions: Vec<Vec3> = positions.flat_map(|quad| quad.positions).collect();
                let min = positions.iter().fold(Vec3::INFINITY, |min, p| min.min(*p));
                let max = positions
                    .iter()
                    .fold(Vec3::NEG_INFINITY, |max, p| max.max(*p));
                (min, max)
            })
            .collect();
        assert_eq!(
            bounds,
            [
                (Vec3::ZERO, Vec3::new(1.0, 0.5625, 1.0)),
                (Vec3::Z, Vec3::new(1.0, 0.5625, 2.0)),
            ]
        );
    }

    fn a_composite_of_one_collapses_and_a_special_keeps_only_its_display(models: &ItemModels) {
        assert!(matches!(
            models.get("minecraft:shield"),
            BakedNode::Condition { .. }
        ));
        let BakedNode::Special { properties, .. } = models.get("minecraft:conduit") else {
            panic!("conduit is special");
        };
        assert!(models.model(*properties).unwrap().quads.is_empty());
    }

    fn display_matrix_keeps_ground_distinct_from_gui(models: &ItemModels) {
        for item in ["minecraft:stone", "minecraft:diamond_sword"] {
            let BakedNode::Model { model, .. } = models.get(item) else {
                panic!("{item} is a plain model");
            };
            let baked = models.model(*model).unwrap();
            assert_ne!(
                baked.display_matrix(DisplayContext::Ground),
                baked.display_matrix(DisplayContext::Gui),
                "{item} has distinct ground and gui transforms"
            );
        }
    }
}
