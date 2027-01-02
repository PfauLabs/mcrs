use mcrs_minecraft_registries::{Declaration, Diagnostic, Diagnostics, Registries};
use mcrs_minecraft_resource::{
    Registered, RegistryKey, RegistryValue, ResourceKeyBuf, ResourceLocationBuf, TagKeyBuf, rl,
};
use mcrs_minecraft_resource_id::{Namer, Resolver};
use serde::{Deserialize, Serialize};

pub fn rl(text: &str) -> ResourceLocationBuf {
    ResourceLocationBuf::read(text).unwrap()
}

pub struct DamageType;

impl Registered for DamageType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:damage_type"));
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Damage {
    pub message_id: String,
    pub exhaustion: f32,
}

impl RegistryValue for Damage {
    type Registry = DamageType;
}

mcrs_minecraft_registries::resolve_as_is!(Damage);

pub fn synced_damage() -> Vec<Declaration> {
    vec![Declaration::data::<Damage>().synced().into()]
}

pub fn damage(message_id: &str) -> String {
    format!(r#"{{"message_id":"{message_id}","exhaustion":0.1}}"#)
}

pub fn names(registries: &Registries) -> Vec<String> {
    let entries = registries.entries::<DamageType>().unwrap();
    entries.names().iter().map(ToString::to_string).collect()
}

pub fn tag(registries: &Registries, tag: &str) -> Option<Vec<String>> {
    let tags = registries.tags::<DamageType>().unwrap();
    let id = tags.id(&TagKeyBuf::from_location(rl(tag)))?;
    Some(
        tags.members(id)
            .map(|member| registries.name(member).unwrap().to_string())
            .collect(),
    )
}

pub fn value<'r>(registries: &'r Registries, name: &str) -> &'r Damage {
    let id = registries
        .id(&ResourceKeyBuf::from_location(rl(name)))
        .unwrap();
    registries.registry::<Damage>().unwrap().get(id).unwrap()
}

pub fn report_errors<T>(result: &Result<T, Diagnostics>) -> Vec<Diagnostic> {
    let Err(report) = result else {
        return Vec::new();
    };
    let errors = report.iter().filter(|d| d.report_key().is_some());
    errors.cloned().collect()
}
