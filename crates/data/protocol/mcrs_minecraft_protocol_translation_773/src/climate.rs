use alloc::string::{String, ToString};

use mcrs_minecraft_dimension::Skybox;
use mcrs_minecraft_environment_attribute::{
    AttributeType, AttributeValue, BedRule774, fold_bed_rule_774, fold_layers,
};
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_protocol::nbt::{CompoundRef, NbtCompound, TagRef};
use mcrs_minecraft_protocol_translation_core::TranslateError;

pub(crate) const ATTRIBUTES: &str = "attributes";
pub(crate) const SKYBOX: &str = "skybox";
const UNTRANSLATABLE: TranslateError = TranslateError::Unsupported;

pub(crate) struct Climate {
    pub(crate) key: String,
    pub(crate) attributes: Option<NbtCompound>,
    pub(crate) end_sky: bool,
}

impl Climate {
    pub(crate) fn of(key: &str, body: TagRef<'_>) -> Self {
        let root = body.as_compound();
        Self {
            key: key.to_string(),
            attributes: root
                .and_then(|root| root.get_compound(ATTRIBUTES))
                .map(CompoundRef::to_compound),
            end_sky: root
                .and_then(|root| root.get_str(SKYBOX))
                .and_then(|name| Skybox::from_name(&name))
                == Some(Skybox::End),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Layers<'a> {
    pub(crate) dimension: Option<CompoundRef<'a>>,
    pub(crate) biome: Option<CompoundRef<'a>>,
}

impl<'a> Layers<'a> {
    fn maps(self) -> impl Iterator<Item = CompoundRef<'a>> {
        [self.dimension, self.biome].into_iter().flatten()
    }

    pub(crate) fn listed(self, attribute: EnvironmentAttribute) -> bool {
        self.dimension
            .is_some_and(|map| map.contains_key(attribute.as_static_str()))
    }

    pub(crate) fn value(
        self,
        attribute: EnvironmentAttribute,
    ) -> Result<AttributeValue, TranslateError> {
        fold_layers(attribute, self.maps()).map_err(|_| UNTRANSLATABLE)
    }

    pub(crate) fn float(self, attribute: EnvironmentAttribute) -> Result<f32, TranslateError> {
        self.value(attribute)?.as_float().ok_or(UNTRANSLATABLE)
    }

    pub(crate) fn boolean(self, attribute: EnvironmentAttribute) -> Result<bool, TranslateError> {
        self.value(attribute)?.as_boolean().ok_or(UNTRANSLATABLE)
    }

    pub(crate) fn rgb(self, attribute: EnvironmentAttribute) -> Result<[f32; 3], TranslateError> {
        self.value(attribute)?.as_rgb().ok_or(UNTRANSLATABLE)
    }

    pub(crate) fn bed_rule(self) -> Result<Option<BedRule774>, TranslateError> {
        fold_bed_rule_774(self.maps()).map_err(|_| UNTRANSLATABLE)
    }
}

pub(crate) fn rgb_value(tag: TagRef<'_>) -> Option<[f32; 3]> {
    AttributeValue::read_network(AttributeType::RgbColor, tag.into())
        .ok()?
        .as_rgb()
}
