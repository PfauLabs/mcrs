use std::collections::BTreeMap;

use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_feature::template::Template;

#[derive(Clone, Default)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct WorldgenTemplates(pub BTreeMap<ResourceLocationBuf, Template>);
