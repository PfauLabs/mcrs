use std::collections::HashMap;

use mcrs_minecraft_pack_file::{Json, JsonObject, PackFileError};
use mcrs_molang::ResourceKind;

const ARRAY_GROUPS: [(&str, ResourceKind); 3] = [
    ("geometries", ResourceKind::Geometry),
    ("materials", ResourceKind::Material),
    ("textures", ResourceKind::Texture),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArraySource {
    pub kind: ResourceKind,
    pub name: String,
    pub elements: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RenderControllerSource {
    pub geometry: Option<Json>,
    pub has_color: bool,
    pub textures: Vec<Json>,
    pub part_visibility: Vec<(String, Json)>,
    pub arrays: Vec<ArraySource>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RenderControllerLibrary {
    controllers: HashMap<String, RenderControllerSource>,
}

impl RenderControllerLibrary {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_file(&mut self, text: &str) -> Result<(), PackFileError> {
        let root = Json::parse_lenient(text).map_err(PackFileError::Syntax)?;
        let controllers = root
            .as_object()
            .and_then(|root| root.get("render_controllers"))
            .and_then(Json::as_object)
            .ok_or(PackFileError::NoRoot("render_controllers"))?;
        for (identifier, controller) in controllers.iter() {
            if let Some(controller) = controller.as_object() {
                self.controllers.insert(
                    identifier.to_owned(),
                    RenderControllerSource::read(controller),
                );
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn get(&self, identifier: &str) -> Option<&RenderControllerSource> {
        self.controllers.get(identifier)
    }
}

impl RenderControllerSource {
    fn read(object: &JsonObject) -> Self {
        let textures = match object.get("textures").and_then(Json::as_array) {
            Some(textures) => textures.to_vec(),
            None => vec![Json::String("Texture.default".into())],
        };
        let part_visibility = object
            .get("part_visibility")
            .and_then(Json::as_array)
            .unwrap_or_default()
            .iter()
            .filter_map(Json::as_object)
            .flat_map(|element| {
                element
                    .iter()
                    .map(|(pattern, value)| (pattern.to_owned(), value.clone()))
            })
            .collect();
        Self {
            geometry: object.get("geometry").cloned(),
            has_color: object.get("color").is_some(),
            textures,
            part_visibility,
            arrays: arrays(object),
        }
    }
}

fn arrays(object: &JsonObject) -> Vec<ArraySource> {
    let Some(groups) = object.get("arrays").and_then(Json::as_object) else {
        return Vec::new();
    };
    ARRAY_GROUPS
        .iter()
        .filter_map(|(group, kind)| Some((*kind, groups.get(group)?.as_object()?)))
        .flat_map(|(kind, group)| {
            group.iter().map(move |(name, elements)| ArraySource {
                kind,
                name: name.to_ascii_lowercase(),
                elements: elements
                    .as_array()
                    .unwrap_or_default()
                    .iter()
                    .map(|element| element.as_str().unwrap_or_default().to_ascii_lowercase())
                    .collect(),
            })
        })
        .collect()
}
