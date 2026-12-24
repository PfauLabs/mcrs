use alloc::string::{String, ToString};

use mcrs_minecraft_dimension::Skybox;
use mcrs_minecraft_dispatch::BufferedValue;
use mcrs_minecraft_environment_attribute::{
    AttributeType, AttributeValue, BedRule774, fold_bed_rule_774, fold_layers,
};
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_nbt_serde::tag_deserializer::TagDeserializer;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_core::TranslateError;
use serde::Deserialize;

pub(crate) const ATTRIBUTES: &str = "attributes";
pub(crate) const SKYBOX: &str = "skybox";
const UNTRANSLATABLE: TranslateError = TranslateError::Unsupported;

pub(crate) struct Climate {
    pub(crate) key: String,
    pub(crate) attributes: Option<NbtCompound>,
    pub(crate) end_sky: bool,
}

impl Climate {
    pub(crate) fn of(key: &str, body: &NbtTag) -> Self {
        let root = body.extract_compound();
        Self {
            key: key.to_string(),
            attributes: root.and_then(|root| root.get_compound(ATTRIBUTES)).cloned(),
            end_sky: root
                .and_then(|root| root.get_string(SKYBOX))
                .and_then(Skybox::from_name)
                == Some(Skybox::End),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Layers<'a> {
    pub(crate) dimension: Option<&'a NbtCompound>,
    pub(crate) biome: Option<&'a NbtCompound>,
}

impl<'a> Layers<'a> {
    fn maps(self) -> impl Iterator<Item = &'a NbtCompound> {
        [self.dimension, self.biome].into_iter().flatten()
    }

    pub(crate) fn listed(self, attribute: EnvironmentAttribute) -> bool {
        self.dimension
            .is_some_and(|map| map.get(attribute.as_static_str()).is_some())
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

pub(crate) fn rgb_value(tag: &NbtTag) -> Option<[f32; 3]> {
    let source = BufferedValue::deserialize(TagDeserializer(tag)).ok()?;
    AttributeValue::read_network(AttributeType::RgbColor, source.view())
        .ok()?
        .as_rgb()
}
