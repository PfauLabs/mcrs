use mcrs_minecraft_data_value::{DataKind, DataValue, DataValueRef, ReadError, data_value};
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};
use std::fmt;

use mcrs_minecraft_codec::{
    CompactList, ObjectOnly, RgbInt, Validate, default_true, is_default, is_true,
};

use crate::item_model_error::ClientItemError;
use mcrs_minecraft_core::MainArm;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item::{DyeColor, ScratchNames};
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_component_key::registry_keys::TrimMaterial;
use mcrs_minecraft_item_shape::RootId;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape_codec::SavedSeed;
use serde::de::{DeserializeSeed, Error as _};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::component_case::ComponentCase;
use crate::item_model_transform::Transformation;

fn one() -> f32 {
    1.0
}

fn is_one(value: &f32) -> bool {
    *value == 1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientItem {
    pub model: UnbakedItemModel,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub hand_animation_on_swap: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub oversized_in_gui: bool,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub swap_animation_scale: f32,
}

impl ClientItem {
    pub fn parse(bytes: &[u8]) -> Result<Self, ClientItemError> {
        let ObjectOnly(item): ObjectOnly<Self> =
            serde_json::from_slice(bytes).map_err(ClientItemError::Json)?;
        item.validate().map_err(ClientItemError::Invalid)?;
        Ok(item)
    }
}

impl Validate for ClientItem {
    fn validate(&self) -> Result<(), String> {
        self.model.validate()
    }
}

#[data_value]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum UnbakedItemModel {
    #[serde(rename = "minecraft:empty", alias = "empty")]
    Empty,
    #[serde(rename = "minecraft:model", alias = "model")]
    Model {
        model: ResourceLocationBuf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transformation: Option<Transformation>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tints: Vec<TintSource>,
    },
    #[serde(rename = "minecraft:composite", alias = "composite")]
    Composite {
        models: Vec<UnbakedItemModel>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transformation: Option<Transformation>,
    },
    #[serde(rename = "minecraft:condition", alias = "condition")]
    Condition {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transformation: Option<Transformation>,
        #[serde(flatten)]
        property: ConditionProperty,
        on_true: Box<UnbakedItemModel>,
        on_false: Box<UnbakedItemModel>,
    },
    #[serde(rename = "minecraft:select", alias = "select")]
    Select {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transformation: Option<Transformation>,
        #[serde(flatten)]
        switch: SelectSwitch,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fallback: Option<Box<UnbakedItemModel>>,
    },
    #[serde(rename = "minecraft:range_dispatch", alias = "range_dispatch")]
    RangeDispatch {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transformation: Option<Transformation>,
        #[serde(flatten)]
        property: RangeProperty,
        #[serde(default = "one", skip_serializing_if = "is_one")]
        scale: f32,
        entries: Vec<RangeEntry>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fallback: Option<Box<UnbakedItemModel>>,
    },
    #[serde(rename = "minecraft:special", alias = "special")]
    Special {
        base: ResourceLocationBuf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transformation: Option<Transformation>,
        model: SpecialModel,
    },
    #[serde(
        rename = "minecraft:bundle/selected_item",
        alias = "bundle/selected_item"
    )]
    BundleSelectedItem,
}

impl UnbakedItemModel {
    pub fn children(&self) -> Vec<&UnbakedItemModel> {
        match self {
            Self::Empty | Self::BundleSelectedItem | Self::Model { .. } | Self::Special { .. } => {
                Vec::new()
            }
            Self::Composite { models, .. } => models.iter().collect(),
            Self::Condition {
                on_true, on_false, ..
            } => vec![on_true, on_false],
            Self::Select {
                switch, fallback, ..
            } => switch
                .case_models()
                .into_iter()
                .chain(fallback.as_deref())
                .collect(),
            Self::RangeDispatch {
                entries, fallback, ..
            } => entries
                .iter()
                .map(|entry| &entry.model)
                .chain(fallback.as_deref())
                .collect(),
        }
    }

    pub fn walk(&self) -> Vec<&UnbakedItemModel> {
        let mut out = vec![self];
        let mut i = 0;
        while let Some(&node) = out.get(i) {
            out.extend(node.children());
            i += 1;
        }
        out
    }
}

impl Validate for UnbakedItemModel {
    fn validate(&self) -> Result<(), String> {
        for node in self.walk() {
            match node {
                Self::Select { switch, .. } => switch.validate()?,
                Self::Model { tints, .. } => {
                    for tint in tints {
                        tint.validate()?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RangeEntry {
    pub threshold: f32,
    pub model: UnbakedItemModel,
}

#[data_value]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "property")]
pub enum ConditionProperty {
    #[serde(rename = "minecraft:damaged", alias = "damaged")]
    Damaged,
    #[serde(rename = "minecraft:broken", alias = "broken")]
    Broken,
    #[serde(rename = "minecraft:has_component", alias = "has_component")]
    HasComponent {
        component: DataComponentType,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        ignore_default: bool,
    },
    #[serde(rename = "minecraft:component", alias = "component")]
    Component(ComponentMatches),
    #[serde(rename = "minecraft:custom_model_data", alias = "custom_model_data")]
    CustomModelData {
        #[serde(default, skip_serializing_if = "is_default")]
        index: u32,
    },
    #[serde(rename = "minecraft:using_item", alias = "using_item")]
    UsingItem,
    #[serde(rename = "minecraft:selected", alias = "selected")]
    Selected,
    #[serde(rename = "minecraft:carried", alias = "carried")]
    Carried,
    #[serde(rename = "minecraft:extended_view", alias = "extended_view")]
    ExtendedView,
    #[serde(rename = "minecraft:keybind_down", alias = "keybind_down")]
    KeybindDown { keybind: String },
    #[serde(rename = "minecraft:view_entity", alias = "view_entity")]
    ViewEntity,
    #[serde(rename = "minecraft:fishing_rod/cast", alias = "fishing_rod/cast")]
    FishingRodCast,
    #[serde(
        rename = "minecraft:bundle/has_selected_item",
        alias = "bundle/has_selected_item"
    )]
    BundleHasSelectedItem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentKind {
    Predicate(DataComponentPredicateType),
    Component(DataComponentType),
}

impl ComponentKind {
    fn read(id: &str) -> Option<Self> {
        DataComponentPredicateType::read(id)
            .map(Self::Predicate)
            .or_else(|| DataComponentType::read(id).map(Self::Component))
    }

    fn id(self) -> &'static str {
        match self {
            Self::Predicate(kind) => kind.as_static_str(),
            Self::Component(kind) => kind.as_static_str(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ComponentMatches {
    pub kind: ComponentKind,
    pub saved: DataValue,
    pub value: Vec<u8>,
    pub slot: Option<u32>,
}

impl Serialize for ComponentMatches {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(2))?;
        map.serialize_entry("predicate", self.kind.id())?;
        map.serialize_entry("value", &self.saved)?;
        map.end()
    }
}

#[derive(Deserialize)]
struct MatchesForm {
    predicate: String,
    value: DataValue,
}

impl<'de> Deserialize<'de> for ComponentMatches {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let MatchesForm {
            predicate,
            value: saved,
        } = MatchesForm::deserialize(d)?;
        let kind = ComponentKind::read(&predicate).ok_or_else(|| {
            D::Error::custom(format_args!(
                "`{predicate}` is neither a data component predicate type nor a component type"
            ))
        })?;
        let value = predicate_bytes(kind, saved.as_ref()).map_err(D::Error::custom)?;
        Ok(ComponentMatches {
            kind,
            saved,
            value,
            slot: None,
        })
    }
}

fn predicate_bytes(kind: ComponentKind, saved: DataValueRef<'_>) -> Result<Vec<u8>, ReadError> {
    let mut value = Vec::new();
    match kind {
        ComponentKind::Component(_) if saved.kind() == DataKind::Map => {}
        ComponentKind::Component(_) => {
            return Err(ReadError::custom(
                "the value of a component type is not an object",
            ));
        }
        ComponentKind::Predicate(kind) => {
            let names = ScratchNames::of([saved]);
            SavedSeed::at_root(
                SHAPES,
                RootId::Predicate(kind.id().number()),
                &names,
                &mut value,
            )
            .ok_or_else(|| ReadError::custom("no saved form for this data component predicate"))?
            .deserialize(saved.into_deserializer())?;
        }
    }
    Ok(value)
}

#[derive(Debug, Clone)]
pub struct Case<T> {
    pub when: Vec<T>,
    pub model: UnbakedItemModel,
}

impl<T> Case<T> {
    fn models(cases: &[Self]) -> Vec<&UnbakedItemModel> {
        cases.iter().map(|case| &case.model).collect()
    }
}

impl<T: PartialEq + fmt::Debug> Case<T> {
    fn validate_all(cases: &[Self]) -> Result<(), String> {
        if cases.is_empty() {
            return Err("Empty case list".to_owned());
        }
        let values: Vec<&T> = cases.iter().flat_map(|case| &case.when).collect();
        let duplicates: Vec<String> = values
            .iter()
            .enumerate()
            .filter(|(i, v)| {
                values.iter().take(*i).all(|other| other != *v)
                    && values.iter().skip(i + 1).any(|other| other == *v)
            })
            .map(|(_, v)| format!("{v:?}"))
            .collect();
        if duplicates.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "Duplicate case conditions: {}",
                duplicates.join(", ")
            ))
        }
    }
}

impl<T: Serialize> Serialize for Case<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(2))?;
        match &self.when[..] {
            [only] => map.serialize_entry("when", only)?,
            list => map.serialize_entry("when", list)?,
        }
        map.serialize_entry("model", &self.model)?;
        map.end()
    }
}

#[derive(Deserialize)]
struct CaseForm<T> {
    when: T,
    model: UnbakedItemModel,
}

impl<T> CaseForm<T> {
    fn case<U, E: serde::de::Error>(self, read: impl FnOnce(T) -> Vec<U>) -> Result<Case<U>, E> {
        let when = read(self.when);
        if when.is_empty() {
            return Err(E::custom("List must have contents"));
        }
        Ok(Case {
            when,
            model: self.model,
        })
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Case<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        CaseForm::<CompactList<T>>::deserialize(d)?.case(|CompactList(when)| when)
    }
}

#[data_value]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "property")]
pub enum SelectSwitch {
    #[serde(rename = "minecraft:trim_material", alias = "trim_material")]
    TrimMaterial {
        cases: Vec<Case<ResourceKeyBuf<TrimMaterial>>>,
    },
    #[serde(rename = "minecraft:display_context", alias = "display_context")]
    DisplayContext { cases: Vec<Case<DisplayContext>> },
    #[serde(rename = "minecraft:block_state", alias = "block_state")]
    BlockState {
        block_state_property: String,
        cases: Vec<Case<String>>,
    },
    #[serde(rename = "minecraft:charge_type", alias = "charge_type")]
    ChargeType { cases: Vec<Case<ChargeType>> },
    #[serde(rename = "minecraft:custom_model_data", alias = "custom_model_data")]
    CustomModelData {
        #[serde(default, skip_serializing_if = "is_default")]
        index: u32,
        cases: Vec<Case<String>>,
    },
    #[serde(rename = "minecraft:main_hand", alias = "main_hand")]
    MainHand { cases: Vec<Case<MainArm>> },
    #[serde(rename = "minecraft:local_time", alias = "local_time")]
    LocalTime {
        pattern: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        locale: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        time_zone: Option<String>,
        cases: Vec<Case<String>>,
    },
    #[serde(
        rename = "minecraft:context_entity_type",
        alias = "context_entity_type"
    )]
    ContextEntityType {
        cases: Vec<Case<ResourceKeyBuf<EntityType>>>,
    },
    #[serde(rename = "minecraft:context_dimension", alias = "context_dimension")]
    ContextDimension {
        cases: Vec<Case<ResourceKeyBuf<Dimension>>>,
    },
    #[serde(rename = "minecraft:component", alias = "component")]
    Component(ComponentSwitch),
}

impl SelectSwitch {
    pub fn case_models(&self) -> Vec<&UnbakedItemModel> {
        match self {
            Self::TrimMaterial { cases } => Case::models(cases),
            Self::DisplayContext { cases } => Case::models(cases),
            Self::BlockState { cases, .. } => Case::models(cases),
            Self::ChargeType { cases } => Case::models(cases),
            Self::CustomModelData { cases, .. } => Case::models(cases),
            Self::MainHand { cases } => Case::models(cases),
            Self::LocalTime { cases, .. } => Case::models(cases),
            Self::ContextEntityType { cases } => Case::models(cases),
            Self::ContextDimension { cases } => Case::models(cases),
            Self::Component(switch) => Case::models(&switch.cases),
        }
    }
}

impl Validate for SelectSwitch {
    fn validate(&self) -> Result<(), String> {
        match self {
            Self::TrimMaterial { cases } => Case::validate_all(cases),
            Self::DisplayContext { cases } => Case::validate_all(cases),
            Self::BlockState { cases, .. } => Case::validate_all(cases),
            Self::ChargeType { cases } => Case::validate_all(cases),
            Self::CustomModelData { cases, .. } => Case::validate_all(cases),
            Self::MainHand { cases } => Case::validate_all(cases),
            Self::LocalTime { cases, .. } => Case::validate_all(cases),
            Self::ContextEntityType { cases } => Case::validate_all(cases),
            Self::ContextDimension { cases } => Case::validate_all(cases),
            Self::Component(switch) => Case::validate_all(&switch.cases),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ComponentSwitch {
    pub component: DataComponentType,
    pub cases: Vec<Case<ComponentCase>>,
}

impl Serialize for ComponentSwitch {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(2))?;
        map.serialize_entry("component", self.component.as_static_str())?;
        map.serialize_entry("cases", &self.cases)?;
        map.end()
    }
}

#[derive(Deserialize)]
struct SwitchForm {
    component: String,
    cases: Vec<CaseForm<DataValue>>,
}

impl<'de> Deserialize<'de> for ComponentSwitch {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let SwitchForm { component, cases } = SwitchForm::deserialize(d)?;
        let component = DataComponentType::read(&component).ok_or_else(|| {
            D::Error::custom(format_args!("unknown data component `{component}`"))
        })?;
        if !component.is_persistent() {
            return Err(D::Error::custom("Component can't be serialized"));
        }
        let mut cases = cases
            .into_iter()
            .map(|form| {
                let when =
                    ComponentCase::load_all(component, &form.when).map_err(D::Error::custom)?;
                form.case(|_| when)
            })
            .collect::<Result<Vec<_>, _>>()?;
        ComponentCase::link_all(cases.iter_mut().flat_map(|case| &mut case.when), component)
            .map_err(D::Error::custom)?;
        Ok(ComponentSwitch { component, cases })
    }
}

#[data_value]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "property")]
pub enum RangeProperty {
    #[serde(rename = "minecraft:damage", alias = "damage")]
    Damage {
        #[serde(default = "default_true", skip_serializing_if = "is_true")]
        normalize: bool,
    },
    #[serde(rename = "minecraft:count", alias = "count")]
    Count {
        #[serde(default = "default_true", skip_serializing_if = "is_true")]
        normalize: bool,
    },
    #[serde(rename = "minecraft:custom_model_data", alias = "custom_model_data")]
    CustomModelData {
        #[serde(default, skip_serializing_if = "is_default")]
        index: u32,
    },
    #[serde(rename = "minecraft:cooldown", alias = "cooldown")]
    Cooldown,
    #[serde(rename = "minecraft:bundle/fullness", alias = "bundle/fullness")]
    BundleFullness,
    #[serde(rename = "minecraft:crossbow/pull", alias = "crossbow/pull")]
    CrossbowPull,
    #[serde(rename = "minecraft:use_duration", alias = "use_duration")]
    UseDuration {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        remaining: bool,
    },
    #[serde(rename = "minecraft:use_cycle", alias = "use_cycle")]
    UseCycle {
        #[serde(default = "one", skip_serializing_if = "is_one")]
        period: f32,
    },
    #[serde(rename = "minecraft:time", alias = "time")]
    Time {
        #[serde(default = "default_true", skip_serializing_if = "is_true")]
        wobble: bool,
        source: TimeSource,
    },
    #[serde(rename = "minecraft:compass", alias = "compass")]
    Compass {
        #[serde(default = "default_true", skip_serializing_if = "is_true")]
        wobble: bool,
        target: CompassTarget,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeSource {
    Random,
    Daytime,
    MoonPhase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompassTarget {
    None,
    Lodestone,
    Spawn,
    Recovery,
}

#[data_value]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum TintSource {
    #[serde(rename = "minecraft:constant", alias = "constant")]
    Constant {
        #[serde(deserialize_with = "RgbInt::deserialize_cut")]
        value: RgbInt,
    },
    #[serde(rename = "minecraft:dye", alias = "dye")]
    Dye {
        #[serde(deserialize_with = "RgbInt::deserialize_cut")]
        default: RgbInt,
    },
    #[serde(rename = "minecraft:potion", alias = "potion")]
    Potion {
        #[serde(deserialize_with = "RgbInt::deserialize_cut")]
        default: RgbInt,
    },
    #[serde(rename = "minecraft:firework", alias = "firework")]
    Firework {
        #[serde(deserialize_with = "RgbInt::deserialize_cut")]
        default: RgbInt,
    },
    #[serde(rename = "minecraft:grass", alias = "grass")]
    Grass { temperature: f32, downfall: f32 },
    #[serde(rename = "minecraft:custom_model_data", alias = "custom_model_data")]
    CustomModelData {
        #[serde(default, skip_serializing_if = "is_default")]
        index: u32,
        #[serde(deserialize_with = "RgbInt::deserialize_cut")]
        default: RgbInt,
    },
    #[serde(rename = "minecraft:team", alias = "team")]
    Team {
        #[serde(deserialize_with = "RgbInt::deserialize_cut")]
        default: RgbInt,
    },
}

impl Validate for TintSource {
    fn validate(&self) -> Result<(), String> {
        if let Self::Grass {
            temperature,
            downfall,
        } = self
        {
            for (name, value) in [("temperature", *temperature), ("downfall", *downfall)] {
                if !(0.0..=1.0).contains(&value) {
                    return Err(format!("{name} {value} is outside [0, 1]"));
                }
            }
        }
        Ok(())
    }
}

#[data_value]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum SpecialModel {
    #[serde(rename = "minecraft:bell", alias = "bell")]
    Bell,
    #[serde(rename = "minecraft:banner", alias = "banner")]
    Banner {
        color: DyeColor,
        #[serde(default, skip_serializing_if = "is_default")]
        attachment: BannerAttachment,
    },
    #[serde(rename = "minecraft:book", alias = "book")]
    Book {
        open_angle: f32,
        page1: f32,
        page2: f32,
    },
    #[serde(rename = "minecraft:conduit", alias = "conduit")]
    Conduit,
    #[serde(rename = "minecraft:chest", alias = "chest")]
    Chest {
        texture: ResourceLocationBuf,
        #[serde(default, skip_serializing_if = "is_default")]
        openness: f32,
        #[serde(default, skip_serializing_if = "is_default")]
        chest_type: ChestType,
    },
    #[serde(
        rename = "minecraft:copper_golem_statue",
        alias = "copper_golem_statue"
    )]
    CopperGolemStatue {
        texture: ResourceLocationBuf,
        pose: StatuePose,
    },
    #[serde(rename = "minecraft:head", alias = "head")]
    Head {
        kind: HeadKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        texture: Option<ResourceLocationBuf>,
        #[serde(default, skip_serializing_if = "is_default")]
        animation: f32,
    },
    #[serde(rename = "minecraft:player_head", alias = "player_head")]
    PlayerHead,
    #[serde(rename = "minecraft:shulker_box", alias = "shulker_box")]
    ShulkerBox {
        texture: ResourceLocationBuf,
        #[serde(default, skip_serializing_if = "is_default")]
        openness: f32,
    },
    #[serde(rename = "minecraft:shield", alias = "shield")]
    Shield,
    #[serde(rename = "minecraft:trident", alias = "trident")]
    Trident,
    #[serde(rename = "minecraft:decorated_pot", alias = "decorated_pot")]
    DecoratedPot,
    #[serde(rename = "minecraft:end_cube", alias = "end_cube")]
    EndCube { effect: EndCubeEffect },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BannerAttachment {
    #[default]
    Ground,
    Wall,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChestType {
    #[default]
    Single,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatuePose {
    Standing,
    Sitting,
    Running,
    Star,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeadKind {
    Skeleton,
    WitherSkeleton,
    Player,
    Zombie,
    Creeper,
    Piglin,
    Dragon,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndCubeEffect {
    Portal,
    Gateway,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum DisplayContext {
    None,
    ThirdpersonLefthand,
    ThirdpersonRighthand,
    FirstpersonLefthand,
    FirstpersonRighthand,
    Head,
    Gui,
    Ground,
    Fixed,
    OnShelf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChargeType {
    None,
    Arrow,
    Rocket,
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::Value;

    use super::*;

    fn item_stem(name: &str) -> Option<&str> {
        name.strip_prefix("minecraft/items/")?
            .strip_suffix(".json")
            .filter(|stem| !stem.contains('/'))
    }

    fn corpus() -> Vec<(String, Vec<u8>)> {
        let files = mcrs_minecraft_client_jar::resolve(|name| item_stem(name).is_some()).unwrap();
        let mut files: Vec<(String, Vec<u8>)> = files
            .into_iter()
            .map(|(name, bytes)| (format!("minecraft:{}", item_stem(&name).unwrap()), bytes))
            .collect();
        files.sort();
        files
    }

    fn structurally_equal(a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Number(a), Value::Number(b)) => {
                a.as_f64().map(|v| v as f32) == b.as_f64().map(|v| v as f32)
            }
            (Value::Array(a), Value::Array(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| structurally_equal(a, b))
            }
            (Value::Object(a), Value::Object(b)) => {
                a.len() == b.len()
                    && a.iter()
                        .all(|(k, v)| b.get(k).is_some_and(|w| structurally_equal(v, w)))
            }
            _ => a == b,
        }
    }

    fn json_str<T: Serialize>(v: &T, key: &str) -> String {
        match serde_json::to_value(v).unwrap() {
            Value::Object(map) => map[key].as_str().unwrap().to_owned(),
            other => panic!("{other}"),
        }
    }

    fn parse(json: &str) -> Result<ClientItem, String> {
        ClientItem::parse(json.as_bytes()).map_err(|error| error.to_string())
    }

    fn model(json: &str) -> Result<ClientItem, String> {
        parse(&format!(r#"{{"model": {json}}}"#))
    }

    const LEAF: &str = r#"{"type": "minecraft:model", "model": "minecraft:item/stick"}"#;

    #[test]
    fn hand_written_shapes_the_corpus_lacks_parse_and_round_trip() {
        let cases = [
            format!(r#"{{"type": "minecraft:condition", "property": "minecraft:custom_model_data", "index": 2, "on_true": {LEAF}, "on_false": {LEAF}}}"#),
            format!(r#"{{"type": "minecraft:select", "property": "minecraft:custom_model_data", "index": 1, "cases": [{{"when": ["a", "b"], "model": {LEAF}}}], "fallback": {LEAF}}}"#),
            format!(r#"{{"type": "minecraft:range_dispatch", "property": "minecraft:custom_model_data", "index": 3, "scale": 2.0, "entries": [{{"threshold": 0.5, "model": {LEAF}}}]}}"#),
            r#"{"type": "minecraft:model", "model": "minecraft:item/stick", "tints": [{"type": "minecraft:custom_model_data", "index": 1, "default": -33024}, {"type": "minecraft:team", "default": 16777215}]}"#.to_string(),
            format!(r#"{{"type": "minecraft:select", "property": "minecraft:component", "cases": [{{"when": 3, "model": {LEAF}}}, {{"when": [4, 5], "model": {LEAF}}}], "component": "minecraft:max_stack_size"}}"#),
            format!(r#"{{"type": "minecraft:select", "property": "minecraft:component", "component": "minecraft:dyed_color", "cases": [{{"when": [1, 2], "model": {LEAF}}}]}}"#),
            format!(r#"{{"type": "minecraft:condition", "property": "minecraft:component", "predicate": "minecraft:damage", "value": {{"damage": {{"min": 1}}}}, "on_true": {LEAF}, "on_false": {LEAF}}}"#),
            format!(r#"{{"type": "minecraft:condition", "property": "minecraft:component", "value": {{"durability": 5}}, "predicate": "minecraft:damage", "on_true": {LEAF}, "on_false": {LEAF}}}"#),
            format!(r#"{{"type": "minecraft:range_dispatch", "property": "minecraft:damage", "normalize": false, "entries": [{{"threshold": 1, "model": {LEAF}}}]}}"#),
            format!(r#"{{"type": "minecraft:range_dispatch", "property": "minecraft:count", "entries": [{{"threshold": 1, "model": {LEAF}}}]}}"#),
            r#"{"type": "minecraft:range_dispatch", "property": "minecraft:cooldown", "entries": []}"#.to_string(),
            r#"{"type": "minecraft:model", "model": "minecraft:item/stick", "transformation": {"translation": [0, 1, 0], "left_rotation": [0, 0, 0, 1], "scale": [1, 1, 1], "right_rotation": {"angle": 0.5, "axis": [0, 1, 0]}}}"#.to_string(),
            r#"{"type": "minecraft:model", "model": "minecraft:item/stick", "transformation": [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]}"#.to_string(),
            format!(r#"{{"type": "minecraft:select", "property": "minecraft:main_hand", "cases": [{{"when": "left", "model": {LEAF}}}]}}"#),
            format!(r#"{{"type": "minecraft:condition", "property": "minecraft:keybind_down", "keybind": "key.jump", "on_true": {LEAF}, "on_false": {LEAF}}}"#),
            r#"{"type": "minecraft:special", "base": "minecraft:item/shield", "model": {"type": "minecraft:head", "kind": "dragon", "animation": 0.5}}"#.to_string(),
            r#"{"type": "minecraft:special", "base": "minecraft:item/shield", "model": {"type": "minecraft:book", "open_angle": 1.0, "page1": 0.0, "page2": 0.5}}"#.to_string(),
            r#"{"type": "minecraft:special", "base": "minecraft:item/shield", "model": {"type": "minecraft:end_cube", "effect": "gateway"}}"#.to_string(),
        ];
        for json in &cases {
            let item = model(json).unwrap_or_else(|error| panic!("{json}: {error}"));
            let original: Value = serde_json::from_str(json).unwrap();
            let written = serde_json::to_value(&item.model).unwrap();
            assert!(structurally_equal(&original, &written), "{json}\n{written}");
        }
    }

    #[test]
    fn the_component_switch_reads_its_cases_with_the_components_codec() {
        let item = model(&format!(
            r#"{{"type": "minecraft:select", "property": "minecraft:component", "component": "minecraft:dyed_color", "cases": [{{"when": [255, [1.0, 0.0, 0.0]], "model": {LEAF}}}]}}"#
        ))
        .unwrap();
        let UnbakedItemModel::Select {
            switch: SelectSwitch::Component(switch),
            ..
        } = &item.model
        else {
            panic!("{:?}", item.model);
        };
        assert_eq!(switch.component, DataComponentType::DyedColor);
        let wires: Vec<Option<&[u8]>> = switch.cases[0]
            .when
            .iter()
            .map(|case| case.wire.as_deref())
            .collect();
        assert_eq!(
            wires,
            [Some(&[0, 0, 0, 255][..]), Some(&[255, 255, 0, 0][..])]
        );
    }

    #[test]
    fn an_unknown_field_and_a_null_option_have_no_effect() {
        let same = [
            (
                format!(r#"{{"model": {LEAF}, "extra": true, "swap_animation_scale": null}}"#),
                format!(r#"{{"model": {LEAF}}}"#),
            ),
            (
                format!(
                    r#"{{"model": {{"type": "minecraft:select", "property": "minecraft:custom_model_data", "index": 0.0, "extra": 1, "cases": [{{"when": "a", "model": {LEAF}, "extra": 1}}]}}}}"#
                ),
                format!(
                    r#"{{"model": {{"type": "minecraft:select", "property": "minecraft:custom_model_data", "cases": [{{"when": "a", "model": {LEAF}}}]}}}}"#
                ),
            ),
        ];
        for (json, plain) in &same {
            let written = |json| serde_json::to_value(parse(json).unwrap()).unwrap();
            assert_eq!(written(json), written(plain), "{json}");
        }
    }

    #[test]
    fn malformed_assets_are_refused_at_load() {
        let refused = [
            (format!(r#"{{"type": "minecraft:select", "property": "minecraft:charge_type", "cases": [{{"when": "arrow", "model": {LEAF}}}, {{"when": ["rocket", "arrow"], "model": {LEAF}}}]}}"#), "Duplicate case conditions"),
            (r#"{"type": "minecraft:select", "property": "minecraft:charge_type", "cases": []}"#.to_string(), "Empty case list"),
            (format!(r#"{{"type": "minecraft:select", "property": "minecraft:charge_type", "cases": [{{"when": [], "model": {LEAF}}}]}}"#), "List must have contents"),
            (format!(r#"{{"type": "minecraft:select", "property": "minecraft:component", "component": "minecraft:creative_slot_lock", "cases": [{{"when": {{}}, "model": {LEAF}}}]}}"#), "Component can't be serialized"),
            (format!(r#"{{"type": "minecraft:select", "property": "minecraft:component", "component": "minecraft:enchantment_glint_override", "cases": [{{"when": 1, "model": {LEAF}}}]}}"#), "not a valid saved form"),
            (format!(r#"{{"type": "minecraft:select", "property": "minecraft:component", "component": "minecraft:max_stack_size", "cases": [{{"when": true, "model": {LEAF}}}]}}"#), "not a valid saved form"),
            (r#"{"type": "minecraft:model", "model": "minecraft:item/stick", "tints": [{"type": "minecraft:grass", "temperature": 2.0, "downfall": 0.5}]}"#.to_owned(), "outside [0, 1]"),
            (r#"{"type": "minecraft:special", "base": "minecraft:item/shield", "model": {"type": "minecraft:book", "open_angle": 1.0}}"#.to_owned(), "missing field"),
        ];
        for (json, message) in &refused {
            let error = model(json).expect_err(json);
            assert!(error.contains(message), "{json}: {error}");
        }
    }

    mod exhaustive {
        mod jar {
            use super::super::*;

            #[test]
            #[expect(
                clippy::excessive_nesting,
                reason = "a failure names the file and the kind"
            )]
            fn every_item_model_asset_reads_and_writes_back_structurally_equal() {
                let mut files = 0;
                let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
                let mut properties: BTreeMap<String, usize> = BTreeMap::new();
                let mut tints: BTreeMap<String, usize> = BTreeMap::new();
                let mut swap_scales = 0;
                for (id, bytes) in &corpus() {
                    files += 1;
                    let item =
                        ClientItem::parse(bytes).unwrap_or_else(|error| panic!("{id}: {error}"));
                    let original: Value = serde_json::from_slice(bytes).unwrap();
                    let written = serde_json::to_value(&item).unwrap();
                    assert!(
                        structurally_equal(&original, &written),
                        "{id} did not round-trip:\n{original}\n{written}"
                    );
                    if item.swap_animation_scale != 1.0 {
                        swap_scales += 1;
                    }
                    for node in item.model.walk() {
                        *kinds.entry(json_str(node, "type")).or_default() += 1;
                        match node {
                            UnbakedItemModel::Condition { property, .. } => {
                                let name = format!("condition {}", json_str(property, "property"));
                                *properties.entry(name).or_default() += 1;
                            }
                            UnbakedItemModel::Select { switch, .. } => {
                                let name = format!("select {}", json_str(switch, "property"));
                                *properties.entry(name).or_default() += 1;
                            }
                            UnbakedItemModel::RangeDispatch { property, .. } => {
                                let name = format!("range {}", json_str(property, "property"));
                                *properties.entry(name).or_default() += 1;
                            }
                            UnbakedItemModel::Model { tints: sources, .. } => {
                                for tint in sources {
                                    *tints.entry(json_str(tint, "type")).or_default() += 1;
                                }
                            }
                            _ => {}
                        }
                    }
                }
                assert_eq!(files, 1686);
                assert_eq!(swap_scales, 7);
                let expected_kinds: BTreeMap<String, usize> = [
                    ("minecraft:model", 2281),
                    ("minecraft:special", 91),
                    ("minecraft:select", 71),
                    ("minecraft:composite", 34),
                    ("minecraft:condition", 26),
                    ("minecraft:bundle/selected_item", 17),
                    ("minecraft:range_dispatch", 8),
                ]
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v))
                .collect();
                assert_eq!(kinds, expected_kinds);
                let expected_properties: BTreeMap<String, usize> = [
                    ("select minecraft:trim_material", 29),
                    ("select minecraft:display_context", 26),
                    ("condition minecraft:bundle/has_selected_item", 17),
                    ("select minecraft:block_state", 12),
                    ("condition minecraft:using_item", 5),
                    ("range minecraft:compass", 3),
                    ("range minecraft:time", 2),
                    ("select minecraft:local_time", 2),
                    ("condition minecraft:has_component", 2),
                    ("select minecraft:context_dimension", 1),
                    ("range minecraft:use_cycle", 1),
                    ("condition minecraft:fishing_rod/cast", 1),
                    ("select minecraft:charge_type", 1),
                    ("range minecraft:crossbow/pull", 1),
                    ("condition minecraft:broken", 1),
                    ("range minecraft:use_duration", 1),
                ]
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v))
                .collect();
                assert_eq!(properties, expected_properties);
                let expected_tints: BTreeMap<String, usize> = [
                    ("minecraft:dye", 50),
                    ("minecraft:constant", 11),
                    ("minecraft:grass", 6),
                    ("minecraft:potion", 4),
                    ("minecraft:firework", 1),
                ]
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v))
                .collect();
                assert_eq!(tints, expected_tints);
            }
        }
    }
}
