use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

pub const CONSUME_EFFECT_TYPE: RegistryKey<crate::consume_effect_type_keys::ConsumeEffectType> =
    <crate::consume_effect_type_keys::ConsumeEffectType as Registered>::REGISTRY;

pub const DATA_COMPONENT_PREDICATE_TYPE: RegistryKey<
    crate::data_component_predicate_type_keys::DataComponentPredicateType,
> = <crate::data_component_predicate_type_keys::DataComponentPredicateType as Registered>::REGISTRY;

pub const DATA_COMPONENT_TYPE: RegistryKey<crate::data_component_type_keys::DataComponentType> =
    <crate::data_component_type_keys::DataComponentType as Registered>::REGISTRY;

pub enum Dialog {}

pub const DIALOG: RegistryKey<crate::registry_keys::Dialog> =
    <crate::registry_keys::Dialog as Registered>::REGISTRY;
impl Registered for crate::registry_keys::Dialog {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:dialog"));
}

pub const DIALOG_ACTION_TYPE: RegistryKey<crate::dialog_action_type_keys::DialogActionType> =
    <crate::dialog_action_type_keys::DialogActionType as Registered>::REGISTRY;

pub const DIALOG_BODY_TYPE: RegistryKey<crate::dialog_body_type_keys::DialogBodyType> =
    <crate::dialog_body_type_keys::DialogBodyType as Registered>::REGISTRY;

pub const DIALOG_TYPE: RegistryKey<crate::dialog_type_keys::DialogType> =
    <crate::dialog_type_keys::DialogType as Registered>::REGISTRY;

pub enum DispenseBehaviorValue {}

pub const DISPENSE_BEHAVIOR: RegistryKey<crate::registry_keys::DispenseBehaviorValue> =
    <crate::registry_keys::DispenseBehaviorValue as Registered>::REGISTRY;
impl Registered for crate::registry_keys::DispenseBehaviorValue {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:dispense_behavior"));
}

pub const INPUT_CONTROL_TYPE: RegistryKey<crate::input_control_type_keys::InputControlType> =
    <crate::input_control_type_keys::InputControlType as Registered>::REGISTRY;

pub enum InstrumentValue {}

pub const INSTRUMENT: RegistryKey<crate::registry_keys::InstrumentValue> =
    <crate::registry_keys::InstrumentValue as Registered>::REGISTRY;
impl Registered for crate::registry_keys::InstrumentValue {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:instrument"));
}

pub enum JukeboxSong {}

pub const JUKEBOX_SONG: RegistryKey<crate::registry_keys::JukeboxSong> =
    <crate::registry_keys::JukeboxSong as Registered>::REGISTRY;
impl Registered for crate::registry_keys::JukeboxSong {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:jukebox_song"));
}

pub enum PaintingVariantValue {}

pub const PAINTING_VARIANT: RegistryKey<crate::registry_keys::PaintingVariantValue> =
    <crate::registry_keys::PaintingVariantValue as Registered>::REGISTRY;
impl Registered for crate::registry_keys::PaintingVariantValue {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:painting_variant"));
}

pub enum TrimMaterial {}

pub const TRIM_MATERIAL: RegistryKey<crate::registry_keys::TrimMaterial> =
    <crate::registry_keys::TrimMaterial as Registered>::REGISTRY;
impl Registered for crate::registry_keys::TrimMaterial {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:trim_material"));
}

pub enum TrimPattern {}

pub const TRIM_PATTERN: RegistryKey<crate::registry_keys::TrimPattern> =
    <crate::registry_keys::TrimPattern as Registered>::REGISTRY;
impl Registered for crate::registry_keys::TrimPattern {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:trim_pattern"));
}
