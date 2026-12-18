use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use std::collections::HashMap;

use bevy::math::{DVec3, Mat3, Mat4, Vec3};
use bevy::prelude::Resource;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_registries::Registries;

use crate::case_links::{CaseLinks, PendingCase, PendingCondition};
use crate::component_case::Link;
use crate::item_model_asset::{
    ClientItem, ComponentKind, ComponentMatches, ComponentSwitch, ConditionProperty,
    DisplayContext as AssetDisplayContext, RangeProperty, SelectSwitch, SpecialModel, TintSource,
    UnbakedItemModel,
};
use crate::item_model_context::{ItemModelContext, is_left_hand_context, model_display_context};
use crate::item_model_error::{ItemBakeError, ModelBakeError};
use crate::item_model_eval::Evaluator;
use crate::item_model_generator;
use crate::item_model_transform::{compose, display_matrix};
use crate::model_id::ModelId;
use crate::model_stack_ext::ModelStackExt;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::{Leaf, ValueView, Values};
use mcrs_minecraft_item_table::{ItemTable, StackWithTable};
use mcrs_minecraft_model_file::face_bake::{self, VariantTransform};
use mcrs_minecraft_model_file::model_file::{
    DisplayContext, DisplayTransform, FaceEntry, GuiLight,
};
use mcrs_minecraft_model_file::model_resolver::{MergedModel, ModelResolver};
use mcrs_minecraft_resource_set::atlas::{MISSING_SPRITE, SpriteRegistry};
use mcrs_minecraft_resource_set::colormap::load_colormap;
use mcrs_minecraft_resource_set::resource_set::ResourceSet;

use crate::item_quad::{ItemQuad, element_quads, plain_element};

#[derive(Debug, Clone)]
pub struct BakedItemModel {
    pub quads: Vec<ItemQuad>,
    pub display: DisplayTransform,
    pub displays: [Option<DisplayTransform>; 9],
    pub gui_light: GuiLight,
}

impl BakedItemModel {
    #[must_use]
    pub fn display_for(&self, context: DisplayContext) -> DisplayTransform {
        if let Some(transform) = self.displays.get(context.index()).copied().flatten() {
            return transform;
        }
        match context {
            DisplayContext::FirstPersonLeftHand => self
                .displays
                .get(DisplayContext::FirstPersonRightHand.index())
                .copied()
                .flatten()
                .unwrap_or(DisplayTransform::IDENTITY),
            DisplayContext::ThirdPersonLeftHand => self
                .displays
                .get(DisplayContext::ThirdPersonRightHand.index())
                .copied()
                .flatten()
                .unwrap_or(DisplayTransform::IDENTITY),
            DisplayContext::Gui => self.display,
            _ => DisplayTransform::IDENTITY,
        }
    }

    #[must_use]
    pub fn display_for_context(&self, context: AssetDisplayContext) -> DisplayTransform {
        match model_display_context(context) {
            Some(display) => self.display_for(display),
            None => DisplayTransform::IDENTITY,
        }
    }

    #[must_use]
    pub fn context_matrix(&self, context: AssetDisplayContext) -> Mat4 {
        display_matrix(
            self.display_for_context(context),
            is_left_hand_context(context),
        )
    }

    #[must_use]
    pub fn transformed_quads(&self, context: AssetDisplayContext) -> Vec<ItemQuad> {
        let matrix = self.context_matrix(context);
        transformed(self, matrix).quads
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedModelLayer {
    pub model: ModelId,
    pub tints: Vec<u32>,
}

#[derive(Debug, Clone)]
pub struct ResolvedSpecialLayer {
    pub model: SpecialModel,
    pub properties: ModelId,
    pub transform: Mat4,
}

#[derive(Debug, Clone, Default)]
pub struct ResolvedItemModel {
    pub layers: Vec<ResolvedModelLayer>,
    pub specials: Vec<ResolvedSpecialLayer>,
    pub foil: bool,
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
    pub grass_colormap: Option<Vec<u8>>,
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

    #[must_use]
    pub fn resolve_stack(
        &self,
        stack: StackWithTable<'_, ItemTable>,
        registries: Option<&Registries>,
        links: Option<&CaseLinks>,
        context: ItemModelContext,
    ) -> ResolvedItemModel {
        let root = stack_item_model(&stack)
            .and_then(|id| self.by_id.get(&id))
            .unwrap_or(&self.missing);
        let evaluator = Evaluator {
            stack,
            registries,
            links,
            grass_colormap: self.grass_colormap.as_deref(),
            context,
        };
        let mut resolved = ResolvedItemModel {
            layers: Vec::new(),
            specials: Vec::new(),
            foil: stack.has_foil(),
        };
        resolve_node(root, &evaluator, &mut resolved);
        resolved
    }
}

fn stack_item_model<'a>(view: &'a StackWithTable<'_, ItemTable>) -> Option<ResourceLocation<'a>> {
    let value = Values::value(
        view,
        ComponentType(DataComponentType::ItemModel.id().number()),
    )?;
    match ValueView::of(value) {
        Ok(ValueView::Leaf(Leaf::Name(name))) => ResourceLocation::read(name).ok(),
        _ => None,
    }
}

fn resolve_node(node: &BakedNode, evaluator: &Evaluator<'_>, out: &mut ResolvedItemModel) {
    match node {
        BakedNode::Empty | BakedNode::BundleSelectedItem => {}
        BakedNode::Model { model, tints } => {
            let evaluated = tints.iter().map(|source| evaluator.tint(source)).collect();
            out.layers.push(ResolvedModelLayer {
                model: *model,
                tints: evaluated,
            });
        }
        BakedNode::Special {
            model,
            properties,
            transform,
        } => {
            out.specials.push(ResolvedSpecialLayer {
                model: model.clone(),
                properties: *properties,
                transform: *transform,
            });
        }
        BakedNode::Composite(children) => {
            for child in children {
                resolve_node(child, evaluator, out);
            }
        }
        BakedNode::Condition {
            property,
            on_true,
            on_false,
        } => {
            if evaluator.condition(property) {
                resolve_node(on_true, evaluator, out);
            } else {
                resolve_node(on_false, evaluator, out);
            }
        }
        BakedNode::Select {
            switch,
            cases,
            fallback,
        } => {
            let chosen = evaluator
                .select(switch)
                .and_then(|index| cases.get(index))
                .unwrap_or(fallback);
            resolve_node(chosen, evaluator, out);
        }
        BakedNode::RangeDispatch {
            property,
            scale,
            thresholds,
            models,
            fallback,
        } => {
            let value = evaluator.range(property) * scale;
            let chosen = BakedNode::range_index(thresholds, value)
                .and_then(|index| models.get(index))
                .unwrap_or(fallback);
            resolve_node(chosen, evaluator, out);
        }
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
}

pub fn bake_all(
    pack: &ResourceSet,
    sprites: &mut SpriteRegistry,
) -> Result<ItemModels, ItemBakeError> {
    sprites.load_atlases(pack).map_err(ItemBakeError::Atlas)?;
    let missing = missing_model(pack, sprites).map_err(ItemBakeError::Missing)?;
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
    };
    let mut by_id = hashbrown::HashMap::new();
    for (id, bytes) in pack.entries("items", "json") {
        let item = ClientItem::parse(bytes).map_err(|error| ItemBakeError::Asset {
            id: id.clone(),
            error,
        })?;
        let root =
            baker
                .node(&item.model, Mat4::IDENTITY)
                .map_err(|error| ItemBakeError::Item {
                    id: id.clone(),
                    error,
                })?;
        let location = ResourceLocationBuf::read(&id).map_err(ItemBakeError::InvalidId)?;
        by_id.insert(location, root);
    }
    Ok(ItemModels {
        by_id,
        grass_colormap: Some(load_colormap(pack, "grass").map_err(ItemBakeError::Colormap)?),
        missing: BakedNode::Model {
            model: baker.missing,
            tints: Vec::new(),
        },
        models: baker.models,
        pending: baker.pending,
        conditions: baker.conditions,
    })
}

const TRIDENT_TEXTURE: &str = "minecraft:entity/trident/trident";

struct BoxSpec {
    u: f32,
    v: f32,
    origin: [f32; 3],
    size: [f32; 3],
    mirror: bool,
}

const TRIDENT_BOXES: [BoxSpec; 5] = [
    BoxSpec {
        u: 0.0,
        v: 6.0,
        origin: [-0.5, 2.0, -0.5],
        size: [1.0, 25.0, 1.0],
        mirror: false,
    },
    BoxSpec {
        u: 4.0,
        v: 0.0,
        origin: [-1.5, 0.0, -0.5],
        size: [3.0, 2.0, 1.0],
        mirror: false,
    },
    BoxSpec {
        u: 4.0,
        v: 3.0,
        origin: [-2.5, -3.0, -0.5],
        size: [1.0, 4.0, 1.0],
        mirror: false,
    },
    BoxSpec {
        u: 0.0,
        v: 0.0,
        origin: [-0.5, -4.0, -0.5],
        size: [1.0, 4.0, 1.0],
        mirror: false,
    },
    BoxSpec {
        u: 4.0,
        v: 3.0,
        origin: [1.5, -3.0, -0.5],
        size: [1.0, 4.0, 1.0],
        mirror: true,
    },
];

fn push_box_quads(
    entry: &BoxSpec,
    tex_w: f32,
    tex_h: f32,
    sprite: u16,
    atlas: mcrs_minecraft_resource_set::sprite_atlas::SpriteAtlas,
    out: &mut Vec<ItemQuad>,
) {
    let [x, y, z] = entry.origin;
    let [dx, dy, dz] = entry.size;
    let (x0, x1) = if entry.mirror {
        (x + dx, x)
    } else {
        (x, x + dx)
    };
    let (y0, y1) = (y, y + dy);
    let (z0, z1) = (z, z + dz);
    let p = |px: f32, py: f32, pz: f32| Vec3::new(px, py, pz) / 16.0;
    let v19 = p(x0, y0, z0);
    let v20 = p(x1, y0, z0);
    let v21 = p(x1, y1, z0);
    let v22 = p(x0, y1, z0);
    let v23 = p(x0, y0, z1);
    let v24 = p(x1, y0, z1);
    let v25 = p(x1, y1, z1);
    let v26 = p(x0, y1, z1);

    let u0 = entry.u;
    let u1 = u0 + dz;
    let u2 = u1 + dx;
    let u3 = u2 + dx;
    let u4 = u2 + dz;
    let u5 = u4 + dx;
    let vv0 = entry.v;
    let vv1 = vv0 + dz;
    let vv2 = vv1 + dy;

    let faces = [
        ([v24, v23, v19, v20], [u1, vv0, u2, vv1], Direction::Down),
        ([v21, v22, v26, v25], [u2, vv1, u3, vv0], Direction::Up),
        ([v19, v23, v26, v22], [u0, vv1, u1, vv2], Direction::West),
        ([v20, v19, v22, v21], [u1, vv1, u2, vv2], Direction::North),
        ([v24, v20, v21, v25], [u2, vv1, u4, vv2], Direction::East),
        ([v23, v24, v25, v26], [u4, vv1, u5, vv2], Direction::South),
    ];
    for (mut positions, [ua, va, ub, vb], raw_dir) in faces {
        let mut uvs = [
            [ub / tex_w, va / tex_h],
            [ua / tex_w, va / tex_h],
            [ua / tex_w, vb / tex_h],
            [ub / tex_w, vb / tex_h],
        ];
        let dir = if entry.mirror {
            positions.reverse();
            uvs.reverse();
            match raw_dir {
                Direction::West => Direction::East,
                Direction::East => Direction::West,
                other => other,
            }
        } else {
            raw_dir
        };
        out.push(ItemQuad {
            positions,
            uvs,
            dir,
            normal: dir.normal().as_vec3(),
            sprite,
            atlas,
            tint: None,
        });
    }
}

fn bake_trident_quads(
    sprite: u16,
    atlas: mcrs_minecraft_resource_set::sprite_atlas::SpriteAtlas,
) -> Vec<ItemQuad> {
    let mut quads = Vec::with_capacity(TRIDENT_BOXES.len() * 6);
    for entry in &TRIDENT_BOXES {
        push_box_quads(entry, 32.0, 32.0, sprite, atlas, &mut quads);
    }
    quads
}

impl Baker<'_> {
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
        let (display, displays, gui_light) = base
            .index()
            .and_then(|index| self.models.get(index))
            .map(|baked| (baked.display, baked.displays, baked.gui_light))
            .ok_or(ModelBakeError::NotBaked(base))?;
        if matches!(model, SpecialModel::Trident)
            && let Ok(sprite) = self.sprites.intern(self.pack, TRIDENT_TEXTURE)
        {
            let raw = BakedItemModel {
                quads: bake_trident_quads(sprite, self.sprites.atlas(sprite)),
                display,
                displays,
                gui_light,
            };
            let baked = if transform == Mat4::IDENTITY {
                raw
            } else {
                transformed(&raw, transform)
            };
            return Ok(BakedNode::Model {
                model: self.push(baked)?,
                tints: Vec::new(),
            });
        }
        Ok(BakedNode::Special {
            model: model.clone(),
            properties: self.push(BakedItemModel {
                quads: Vec::new(),
                display,
                displays,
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
        if let Some(model) = self.ids.get(id) {
            return Ok(*model);
        }
        let pack = self.pack;
        let resolved = self.resolver.resolve(id);
        let model = bake_model(pack, self.sprites, resolved)?;
        let model = self.push(model)?;
        self.ids.insert(id.to_string(), model);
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
        displays: model.displays,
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
) -> Result<BakedItemModel, ModelBakeError> {
    let mut quads = Vec::new();
    if model.generated {
        for layer in 0..5u32 {
            let Some(texture) = model.textures.get(&format!("layer{layer}")) else {
                break;
            };
            let sprite = sprites.intern(pack, &texture.sprite)?;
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
            let sprite = sprites.intern(pack, &model.sprite(&face.texture).sprite)?;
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
        display: model
            .display(DisplayContext::Gui)
            .unwrap_or(DisplayTransform::IDENTITY),
        displays: model.display,
        gui_light: model.gui_light,
    })
}

fn missing_model(
    pack: &ResourceSet,
    sprites: &mut SpriteRegistry,
) -> Result<BakedItemModel, ModelBakeError> {
    let sprite = sprites.intern(pack, MISSING_SPRITE)?;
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
        quads: element_quads(element, sprite, sprites.atlas(sprite))?,
        display: DisplayTransform::IDENTITY,
        displays: [None; 9],
        gui_light: GuiLight::Side,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_resource_set::sprite_atlas::SpriteAtlas;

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
            display: DisplayTransform::IDENTITY,
            displays: [None; 9],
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
            let models = bake_all(
                ResourceSet::corpus().unwrap(),
                &mut SpriteRegistry::default(),
            )
            .unwrap();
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
            hand_display_transforms_and_specials_bake_for_vanilla_items(&models);
        }

        #[test]
        fn a_model_with_one_transform_is_baked_once_and_identity_reuses_the_plain_model() {
            let pack = ResourceSet::corpus().unwrap();
            let mut sprites = SpriteRegistry::default();
            sprites.load_atlases(pack).unwrap();
            let mut baker = Baker {
                pack,
                resolver: ModelResolver::new(pack.files()),
                sprites: &mut sprites,
                ids: HashMap::new(),
                folded: HashMap::new(),
                models: vec![missing_model(pack, &mut SpriteRegistry::default()).unwrap()],
                missing: ModelId(0),
                pending: Vec::new(),
                conditions: Vec::new(),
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
        assert_eq!(model.display, DisplayTransform::IDENTITY);
    }

    fn an_unknown_id_is_the_missing_cube_without_display_transforms(models: &ItemModels) {
        let BakedNode::Model { model, .. } = models.get("minecraft:no_such_item") else {
            panic!("missing is a plain model");
        };
        let model = models.model(*model).unwrap();
        assert_eq!(model.quads.len(), 6);
        assert_eq!(model.display, DisplayTransform::IDENTITY);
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

    fn hand_display_transforms_and_specials_bake_for_vanilla_items(models: &ItemModels) {
        let BakedNode::Model { model: sword, .. } = models.get("minecraft:diamond_sword") else {
            panic!("diamond_sword is a plain model");
        };
        let sword = models.model(*sword).unwrap();
        assert_ne!(
            sword.display_for(DisplayContext::FirstPersonRightHand),
            DisplayTransform::IDENTITY
        );
        assert_ne!(
            sword.display_for(DisplayContext::ThirdPersonRightHand),
            DisplayTransform::IDENTITY
        );
        let BakedNode::Condition {
            on_true, on_false, ..
        } = models.get("minecraft:shield")
        else {
            panic!("shield switches on using_item");
        };
        let BakedNode::Special {
            model: SpecialModel::Shield,
            properties: blocking_props,
            ..
        } = on_true.as_ref()
        else {
            panic!("blocking shield is a special model");
        };
        let BakedNode::Special {
            model: SpecialModel::Shield,
            properties: idle_props,
            ..
        } = on_false.as_ref()
        else {
            panic!("idle shield is a special model");
        };
        assert_ne!(
            models
                .model(*blocking_props)
                .unwrap()
                .display_for(DisplayContext::FirstPersonRightHand),
            models
                .model(*idle_props)
                .unwrap()
                .display_for(DisplayContext::FirstPersonRightHand),
            "blocking and idle shield keep distinct first-person display transforms"
        );

        let BakedNode::Select { fallback, .. } = models.get("minecraft:trident") else {
            panic!("trident switches on display_context");
        };
        let BakedNode::Condition {
            on_true: trident_throwing,
            on_false: trident_held,
            ..
        } = fallback.as_ref()
        else {
            panic!("trident hand fallback switches on using_item");
        };
        for (label, node) in [("held", trident_held), ("throwing", trident_throwing)] {
            let BakedNode::Model { model, .. } = node.as_ref() else {
                panic!("trident {label} must bake into textured Model quads, got {node:?}");
            };
            let baked = models.model(*model).unwrap();
            assert_eq!(
                baked.quads.len(),
                30,
                "5 trident boxes * 6 faces = 30 quads"
            );
            let mut min_y = f32::INFINITY;
            let mut max_y = f32::NEG_INFINITY;
            for quad in &baked.quads {
                for p in quad.positions {
                    min_y = min_y.min(p.y);
                    max_y = max_y.max(p.y);
                }
                for [u, v] in quad.uvs {
                    assert!(
                        (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v),
                        "uv [{u}, {v}]"
                    );
                }
            }
            assert!(
                (min_y + 27.0 / 16.0).abs() < 1e-4,
                "pole bottom min_y={min_y}"
            );
            assert!(
                (max_y - 4.0 / 16.0).abs() < 1e-4,
                "middle spike tip max_y={max_y}"
            );
        }
    }

    #[test]
    fn display_context_transforms_apply_firstperson_thirdperson_and_lefthand_mirroring() {
        let fp_right = DisplayTransform {
            rotation_deg: Vec3::new(10.0, -90.0, 25.0),
            translation: Vec3::new(0.125, 0.2, 0.0625),
            scale: Vec3::splat(0.68),
        };
        let tp_right = DisplayTransform {
            rotation_deg: Vec3::new(75.0, 45.0, 0.0),
            translation: Vec3::new(0.0625, 0.15625, 0.0),
            scale: Vec3::splat(0.375),
        };
        let gui = DisplayTransform {
            rotation_deg: Vec3::new(30.0, 225.0, 0.0),
            translation: Vec3::ZERO,
            scale: Vec3::splat(0.625),
        };
        let mut displays = [None; 9];
        displays[DisplayContext::FirstPersonRightHand.index()] = Some(fp_right);
        displays[DisplayContext::ThirdPersonRightHand.index()] = Some(tp_right);
        displays[DisplayContext::Gui.index()] = Some(gui);
        let model = BakedItemModel {
            quads: vec![ItemQuad {
                positions: [Vec3::ZERO, Vec3::Y, Vec3::new(1.0, 1.0, 0.0), Vec3::X],
                uvs: [[0.0; 2]; 4],
                dir: Direction::North,
                normal: Direction::North.normal().as_vec3(),
                sprite: 0,
                atlas: SpriteAtlas::Item,
                tint: None,
            }],
            display: gui,
            displays,
            gui_light: GuiLight::Front,
        };
        assert_eq!(model.display_for(DisplayContext::Gui), gui);
        assert_eq!(
            model.display_for(DisplayContext::FirstPersonRightHand),
            fp_right
        );
        assert_eq!(
            model.display_for(DisplayContext::FirstPersonLeftHand),
            fp_right
        );
        assert_eq!(
            model.display_for(DisplayContext::ThirdPersonLeftHand),
            tp_right
        );
        assert_eq!(
            model.display_for(DisplayContext::Head),
            DisplayTransform::IDENTITY
        );

        let right_fp = model
            .context_matrix(crate::item_model_asset::DisplayContext::FirstpersonRighthand)
            .transform_point3(Vec3::new(0.5, 0.5, 0.5));
        let left_fp = model
            .context_matrix(crate::item_model_asset::DisplayContext::FirstpersonLefthand)
            .transform_point3(Vec3::new(0.5, 0.5, 0.5));
        assert!(
            (right_fp.x + left_fp.x).abs() < 1e-5
                && (right_fp.y - left_fp.y).abs() < 1e-5
                && (right_fp.z - left_fp.z).abs() < 1e-5,
            "left-hand first-person mirrors X translation: {right_fp} vs {left_fp}"
        );

        let right_tp = model
            .context_matrix(crate::item_model_asset::DisplayContext::ThirdpersonRighthand)
            .transform_point3(Vec3::new(0.8, 0.6, 0.5));
        let left_tp = model
            .context_matrix(crate::item_model_asset::DisplayContext::ThirdpersonLefthand)
            .transform_point3(Vec3::new(0.2, 0.6, 0.5));
        assert!(
            (right_tp.x + left_tp.x).abs() < 1e-5
                && (right_tp.y - left_tp.y).abs() < 1e-5
                && (right_tp.z - left_tp.z).abs() < 1e-5,
            "left-hand third-person mirrors rotation and translation across X: {right_tp} vs {left_tp}"
        );

        let quads =
            model.transformed_quads(crate::item_model_asset::DisplayContext::FirstpersonRighthand);
        assert_eq!(quads.len(), 1);
        assert!(
            (quads[0].normal.length() - 1.0).abs() < 1e-5,
            "transformed normal stays unit length: {}",
            quads[0].normal
        );
    }
}
