use mcrs_minecraft_entity_animation::{EntityAnimation, EntityQuery, PropertyDeclarations, Rig};
use mcrs_minecraft_pack_file::{ClientEntityFile, DiagnosticKind, FieldCompiler, PackDiagnostic};
use mcrs_molang::{
    Arguments, Expression, Instr, LiteralKey, Milestone, QueryDeclaration, QueryRegistry,
    QueryScope, QuerySlot, Rate, Resource, ResourceKind, ResourceSet, Value, ValueType,
    VariableSlot, string_hash,
};
use mcrs_molang_vm::{QueryValues, ScalarVm};

use crate::bone_pattern::matches_bone;
use crate::layer_choice::{LayerChoice, MAX_PART_PATTERNS, TextureChoice};
use crate::render_controller_file::RenderControllerLibrary;
use crate::render_query::RenderQuery;
use crate::resource_arrays::with_arrays;

#[derive(Clone, Debug, PartialEq)]
pub struct CompiledLayer {
    pub controller: String,
    pub condition: Expression,
    pub geometry: Expression,
    pub texture: Expression,
    pub part_visibility: Vec<(String, Expression)>,
}

impl CompiledLayer {
    fn expressions(&self) -> impl Iterator<Item = &Expression> {
        let parts = self
            .part_visibility
            .iter()
            .map(|(_, expression)| expression);
        [&self.condition, &self.geometry, &self.texture]
            .into_iter()
            .chain(parts)
    }

    fn hides_bone(&self, bone: &str) -> bool {
        self.part_visibility
            .iter()
            .rfind(|(pattern, _)| matches_bone(pattern, bone))
            .is_some_and(|(_, shown)| {
                shown
                    .as_constant()
                    .is_none_or(|shown| shown.as_number() == 0.0)
            })
    }
}

#[derive(Clone, Debug)]
pub struct RenderControllers {
    layers: Vec<CompiledLayer>,
    slots: Vec<Option<RenderQuery>>,
    variables: Vec<VariableSlot>,
}

impl RenderControllers {
    pub fn compile(
        entity: &ClientEntityFile,
        library: &RenderControllerLibrary,
        properties: &PropertyDeclarations,
        rig: &mut Rig,
        diagnostics: &mut Vec<PackDiagnostic>,
    ) -> Self {
        let mut resources = ResourceSet::default();
        for (id, (short, _)) in (0u32..).zip(&entity.geometries) {
            resources.insert(ResourceKind::Geometry, short, id);
        }
        for (id, (short, _)) in (0u32..).zip(&entity.textures) {
            resources.insert(ResourceKind::Texture, short, id);
        }
        for (id, (short, _)) in (0u32..).zip(&entity.materials) {
            resources.insert(ResourceKind::Material, short, id);
        }
        let mut queries = registry(properties);
        let layers = rig.extend_scope(|layout| {
            let mut compiler = FieldCompiler::new(&mut queries, layout, diagnostics);
            compile_layers(entity, library, &resources, &mut compiler)
        });
        let slots = queries
            .slots()
            .map(|(_, key)| {
                let declaration = queries.declaration(key.declaration)?;
                if declaration.name.as_ref() == EQUIPMENT_TEXTURE {
                    let [LiteralKey::String(slot), LiteralKey::String(layer)] =
                        key.arguments.as_slice()
                    else {
                        return None;
                    };
                    return Some(RenderQuery::EquipmentTexture {
                        slot: slot.to_string(),
                        layer: layer.to_string(),
                    });
                }
                EntityQuery::from_declaration(&declaration.name, &key.arguments, properties)
                    .map(RenderQuery::Entity)
            })
            .collect();
        let mut variables = Vec::new();
        for expression in layers.iter().flat_map(CompiledLayer::expressions) {
            for slot in &expression.accesses().variables_read {
                if !variables.contains(slot) {
                    variables.push(*slot);
                }
            }
        }
        Self {
            layers,
            slots,
            variables,
        }
    }

    #[must_use]
    pub fn layer_count(&self) -> usize {
        self.layers.len()
    }

    #[must_use]
    pub fn geometries(&self) -> Vec<usize> {
        let mut geometries = Vec::new();
        for layer in &self.layers {
            resources_of(&layer.geometry, |resource| {
                if resource.kind == ResourceKind::Geometry
                    && !geometries.contains(&(resource.id as usize))
                {
                    geometries.push(resource.id as usize);
                }
            });
        }
        geometries
    }

    #[must_use]
    pub fn hides_bone(&self, bone: &str) -> bool {
        self.layers.iter().any(|layer| layer.hides_bone(bone))
    }

    #[must_use]
    pub fn part_masks(&self, palette: &[String], limit: usize) -> Vec<Vec<u16>> {
        let pattern_mask = |pattern: &str| {
            let mut mask = 0u16;
            for (bit, name) in (0..u16::BITS).zip(palette.iter().take(limit)) {
                if matches_bone(pattern, name) {
                    mask |= 1 << bit;
                }
            }
            mask
        };
        self.layers
            .iter()
            .map(|layer| {
                layer
                    .part_visibility
                    .iter()
                    .map(|(pattern, _)| pattern_mask(pattern))
                    .collect()
            })
            .collect()
    }

    #[must_use]
    pub fn variables(&self) -> &[VariableSlot] {
        &self.variables
    }

    pub fn queries(&self) -> impl Iterator<Item = &RenderQuery> {
        self.slots.iter().flatten()
    }

    pub fn evaluate(
        &self,
        vm: &mut ScalarVm,
        animation: &mut EntityAnimation,
        mut source: impl FnMut(&RenderQuery) -> Option<Value>,
    ) -> Vec<LayerChoice> {
        let mut queries = QueryValues::new(self.slots.len());
        for (slot, query) in (0u16..).zip(&self.slots) {
            let value = query.as_ref().and_then(&mut source);
            queries.set(QuerySlot(slot), value.map(Value::to_raw));
        }
        let mut run = |expression: &Expression| animation.evaluate(vm, expression, &queries);
        let mut choices = Vec::new();
        for (entry, layer) in self.layers.iter().enumerate() {
            if run(&layer.condition).as_number() == 0.0 {
                continue;
            }
            let Value::Resource(geometry) = run(&layer.geometry) else {
                continue;
            };
            if geometry.kind != ResourceKind::Geometry {
                continue;
            }
            let texture = match run(&layer.texture) {
                Value::Resource(texture) if texture.kind == ResourceKind::Texture => {
                    TextureChoice::Named(texture.id as usize)
                }
                Value::String(hash) if hash != string_hash("") => TextureChoice::Identifier(hash),
                _ => continue,
            };
            let mut shown_parts = 0u64;
            for (bit, (_, expression)) in layer.part_visibility.iter().enumerate() {
                if run(expression).as_number() != 0.0 {
                    shown_parts |= 1 << bit;
                }
            }
            choices.push(LayerChoice {
                entry,
                geometry: geometry.id as usize,
                texture,
                shown_parts,
            });
        }
        choices
    }
}

fn resources_of(expression: &Expression, mut found: impl FnMut(Resource)) {
    let program = match expression {
        Expression::Constant(Value::Resource(resource)) => return found(*resource),
        Expression::Constant(_) => return,
        Expression::Program(program) => program,
    };
    for instruction in program.code() {
        match *instruction {
            Instr::LoadKBits { value, .. } => {
                Resource::from_bits(value).into_iter().for_each(&mut found);
            }
            Instr::TableBits { table, .. } => {
                let values = program.tables().get(usize::from(table));
                values
                    .into_iter()
                    .flatten()
                    .filter_map(|value| Resource::from_bits(*value))
                    .for_each(&mut found);
            }
            _ => {}
        }
    }
}

fn compile_layers(
    entity: &ClientEntityFile,
    library: &RenderControllerLibrary,
    resources: &ResourceSet,
    compiler: &mut FieldCompiler<'_>,
) -> Vec<CompiledLayer> {
    let mut layers = Vec::new();
    for entry in &entity.render_controllers {
        let context = format!("{}/{}", entity.identifier, entry.identifier);
        let Some(source) = library.get(&entry.identifier) else {
            compiler.report(
                DiagnosticKind::ContentError,
                &context,
                "no render controller has this identifier",
            );
            continue;
        };
        let resources = match with_arrays(resources, &source.arrays) {
            Ok(resources) => resources,
            Err(error) => {
                compiler.report(DiagnosticKind::LoadError, &context, error.to_string());
                continue;
            }
        };
        let condition = match &entry.condition {
            Some(json) => compiler.try_compile(json, &format!("{context}/condition"), None),
            None => Some(Expression::Constant(Value::Number(1.0))),
        };
        let Some(geometry) = source.geometry.as_ref().and_then(|json| {
            compiler.try_compile(json, &format!("{context}/geometry"), Some(&resources))
        }) else {
            compiler.report(
                DiagnosticKind::LoadError,
                &context,
                "the layer has no geometry",
            );
            continue;
        };
        let texture = source.textures.first().and_then(|json| {
            compiler.try_compile(json, &format!("{context}/textures"), Some(&resources))
        });
        let (Some(condition), Some(texture)) = (condition, texture) else {
            continue;
        };
        if source.part_visibility.len() > MAX_PART_PATTERNS {
            compiler.report(
                DiagnosticKind::Unsupported,
                &context,
                format!("only the first {MAX_PART_PATTERNS} `part_visibility` patterns apply"),
            );
        }
        let part_visibility = source
            .part_visibility
            .iter()
            .take(MAX_PART_PATTERNS)
            .filter_map(|(pattern, json)| {
                let context = format!("{context}/part_visibility/{pattern}");
                Some((pattern.clone(), compiler.try_compile(json, &context, None)?))
            })
            .collect();
        layers.push(CompiledLayer {
            controller: entry.identifier.clone(),
            condition,
            geometry,
            texture,
            part_visibility,
        });
    }
    layers
}

const EQUIPMENT_TEXTURE: &str = "equipment_texture";

fn registry(properties: &PropertyDeclarations) -> QueryRegistry {
    let mut registry = EntityQuery::registry(properties);
    registry.declare(QueryDeclaration {
        name: EQUIPMENT_TEXTURE.into(),
        arguments: Arguments::Literals(2),
        result: ValueType::String,
        rate: Rate::EntityTick,
        scope: QueryScope::Entity,
        milestone: Milestone::One,
    });
    registry
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_entity_animation::{ClipLibrary, ControllerLibrary, QuerySource};

    use super::*;

    const PIG_ENTITY: &str =
        include_str!("../../../../../assets/mcrs/entity/entity/pig.entity.json");
    const PIG_CONTROLLERS: &str = include_str!(
        "../../../../../assets/mcrs/entity/render_controllers/pig.render_controllers.json"
    );

    fn rig(entity: &ClientEntityFile) -> Rig {
        Rig::compile(
            entity,
            &ClipLibrary::new(),
            &ControllerLibrary::new(),
            &PropertyDeclarations::default(),
            &mut Vec::new(),
        )
    }

    fn pig() -> (ClientEntityFile, RenderControllers, EntityAnimation) {
        let entity = ClientEntityFile::parse(PIG_ENTITY).unwrap();
        let mut library = RenderControllerLibrary::new();
        library.add_file(PIG_CONTROLLERS).unwrap();
        let mut diagnostics = Vec::new();
        let mut rig = rig(&entity);
        let controllers = RenderControllers::compile(
            &entity,
            &library,
            &PropertyDeclarations::default(),
            &mut rig,
            &mut diagnostics,
        );
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        (entity, controllers, EntityAnimation::new(&rig, 0))
    }

    #[test]
    fn the_pig_selects_its_geometry_by_age_and_model_and_draws_the_saddle_on_an_adult() {
        let (entity, controllers, mut animation) = pig();
        let mut vm = ScalarVm::new();
        let cases = [
            (false, "normal", true, "geometry.pig", 2),
            (false, "cold", false, "geometry.pig.cold", 1),
            (true, "cold", true, "geometry.pig.baby", 1),
        ];
        for (baby, model, saddled, geometry, layers) in cases {
            let saddle = if saddled {
                "minecraft:entity/equipment/pig_saddle/saddle"
            } else {
                ""
            };
            let choices = controllers.evaluate(&mut vm, &mut animation, |query| {
                Some(match query {
                    RenderQuery::Entity(EntityQuery::IsBaby) => {
                        Value::Number(if baby { 1.0 } else { 0.0 })
                    }
                    RenderQuery::Entity(EntityQuery::VariantModel) => {
                        Value::String(string_hash(model))
                    }
                    RenderQuery::Entity(EntityQuery::VariantAsset) => {
                        Value::String(string_hash("minecraft:entity/pig/pig_cold"))
                    }
                    RenderQuery::EquipmentTexture { .. } => Value::String(string_hash(saddle)),
                    RenderQuery::Entity(_) => Value::Number(0.0),
                })
            });
            assert_eq!(choices.len(), layers, "{baby} {model} {saddled}");
            let body = &choices[0];
            assert_eq!(entity.geometries[body.geometry].1, geometry);
            assert_eq!(
                body.texture,
                TextureChoice::Identifier(string_hash("minecraft:entity/pig/pig_cold"))
            );
        }
    }

    struct Baby(f32);

    impl QuerySource for Baby {
        fn query(&self, query: EntityQuery) -> Option<Value> {
            (query == EntityQuery::IsBaby).then_some(Value::Number(self.0))
        }
    }

    #[test]
    fn a_variable_of_pre_animation_selects_the_texture() {
        let entity = ClientEntityFile::parse(
            r#"{"minecraft:client_entity": {"description": {"identifier": "test:mob",
                "geometry": {"default": "geometry.mob"},
                "textures": {"first": "first", "second": "second", "third": "third"},
                "scripts": {"pre_animation": ["variable.index = query.is_baby ? 2 : 1;"]},
                "render_controllers": ["controller.render.mob"]}}}"#,
        )
        .unwrap();
        let mut library = RenderControllerLibrary::new();
        library
            .add_file(
                r#"{"render_controllers": {"controller.render.mob": {
                    "arrays": {"textures": {"Array.all": ["Texture.first", "Texture.second", "Texture.third"]}},
                    "geometry": "Geometry.default",
                    "textures": ["Array.all[variable.index]"]}}}"#,
            )
            .unwrap();
        let mut diagnostics = Vec::new();
        let mut rig = rig(&entity);
        let controllers = RenderControllers::compile(
            &entity,
            &library,
            &PropertyDeclarations::default(),
            &mut rig,
            &mut diagnostics,
        );
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let mut vm = ScalarVm::new();
        let mut animation = EntityAnimation::new(&rig, 0);
        for (baby, texture) in [(0.0, 1), (1.0, 2)] {
            animation.update_scripts(&rig, &mut vm, 0.0, &Baby(baby));
            let choices = controllers.evaluate(&mut vm, &mut animation, |_| None);
            let textures: Vec<TextureChoice> =
                choices.iter().map(|choice| choice.texture).collect();
            assert_eq!(textures, [TextureChoice::Named(texture)], "baby {baby}");
        }
    }

    #[test]
    fn a_versioned_expression_object_compiles_like_its_expression() {
        let entity = ClientEntityFile::parse(
            r#"{"minecraft:client_entity": {"description": {"identifier": "test:mob",
                "geometry": {"default": "geometry.mob"}, "textures": {"default": "mob"},
                "render_controllers": [{"controller.render.mob": {"expression": "q.is_baby"}}]}}}"#,
        )
        .unwrap();
        let mut library = RenderControllerLibrary::new();
        library
            .add_file(
                r#"{"render_controllers": {"controller.render.mob": {
                    "geometry": {"expression": "Geometry.default", "version": 1},
                    "textures": ["Texture.default"]}}}"#,
            )
            .unwrap();
        let mut diagnostics = Vec::new();
        let mut rig = rig(&entity);
        let controllers = RenderControllers::compile(
            &entity,
            &library,
            &PropertyDeclarations::default(),
            &mut rig,
            &mut diagnostics,
        );
        assert!(
            diagnostics
                .iter()
                .all(|diagnostic| diagnostic.kind == DiagnosticKind::LoadWarning),
            "{diagnostics:#?}"
        );
        let mut vm = ScalarVm::new();
        let mut animation = EntityAnimation::new(&rig, 0);
        for (baby, layers) in [(true, 1), (false, 0)] {
            let choices = controllers.evaluate(&mut vm, &mut animation, |query| {
                Some(Value::Number(match query {
                    RenderQuery::Entity(EntityQuery::IsBaby) if baby => 1.0,
                    _ => 0.0,
                }))
            });
            assert_eq!(choices.len(), layers, "baby {baby}");
        }
    }
}
