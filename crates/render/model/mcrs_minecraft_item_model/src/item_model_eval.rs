use mcrs_minecraft_registries::Registries;

use crate::case_links::CaseLinks;
use crate::component_case::{ComponentCase, Link};
use crate::item_model_asset::{
    Case, CompassTarget, ComponentKind, ComponentMatches, ConditionProperty, RangeProperty,
    SelectSwitch, TimeSource, TintSource,
};
use mcrs_minecraft_codec::RgbInt;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_component_key::registry_keys::TRIM_MATERIAL;
use mcrs_minecraft_item_shape::EntryKey;
use mcrs_minecraft_item_shape::EntryRef;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::Values;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_potion::potion_keys::Potion;

use crate::custom_model_data::CustomModelData;
use crate::item_model_context::{
    CompassTargetPos, HolderContext, ItemModelContext, TickingState, mod_pos,
};
use crate::model_stack_ext::ModelStackExt;
use crate::potion_contents::PotionContents;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_set::colormap::{Colormap, ColormapKind};

fn opaque(color: i32) -> u32 {
    color as u32 | 0xFF00_0000
}

pub struct Evaluator<'a> {
    pub stack: StackWithTable<'a, ItemTable>,
    pub registries: Option<&'a Registries>,
    pub links: Option<&'a CaseLinks>,
    pub grass_colormap: Option<&'a Colormap>,
    pub context: ItemModelContext<'a>,
}

fn scaled(normalize: bool, value: f32, max: f32) -> f32 {
    if normalize {
        (value / max).clamp(0.0, 1.0)
    } else {
        value.min(max).max(0.0)
    }
}

fn weighted_mean(colors: impl Iterator<Item = (u32, u64)>) -> Option<u32> {
    let mut sums = [0_u64; 3];
    let mut total = 0_u64;
    for (color, weight) in colors {
        for (sum, shift) in sums.iter_mut().zip([16, 8, 0]) {
            let channel = weight.checked_mul(u64::from((color >> shift) & 0xFF))?;
            *sum = sum.checked_add(channel)?;
        }
        total = total.checked_add(weight)?;
    }
    let [red, green, blue] = sums.map(|sum| u32::try_from(sum.checked_div(total)?).ok());
    Some(red? << 16 | green? << 8 | blue?)
}

fn firework(colors: impl Iterator<Item = i32>, default: RgbInt) -> u32 {
    weighted_mean(colors.map(|color| (color.cast_unsigned(), 1)))
        .map_or(default.0 as u32, |rgb| 0xFF00_0000 | rgb)
}

fn potion(contents: PotionContents<'_>, default: RgbInt) -> i32 {
    if let Some(color) = contents.custom_color() {
        return color;
    }
    let named = contents
        .potion()
        .and_then(Potion::from_protocol_id)
        .map_or(&[][..], Potion::effects)
        .iter()
        .filter(|effect| effect.show_particles)
        .map(|effect| (effect.effect, effect.amplifier));
    let custom = contents
        .custom_effects()
        .filter(|effect| effect.show_particles)
        .filter_map(|effect| {
            Some((
                MobEffect::from_protocol_id(effect.effect)?,
                effect.amplifier,
            ))
        });
    weighted_mean(
        named
            .chain(custom)
            .map(|(effect, amplifier)| (effect.color(), u64::from(amplifier) + 1)),
    )
    .map_or(default.0, u32::cast_signed)
}

fn grass(colormap: Option<&Colormap>, temperature: f32, downfall: f32) -> u32 {
    0xFF00_0000
        | colormap.map_or(ColormapKind::Grass.default_color(), |colormap| {
            colormap.sample(temperature, downfall)
        })
}

fn position<T, V: ?Sized>(cases: &[Case<T>], value: &V) -> Option<usize>
where
    T: PartialEq<V>,
{
    cases
        .iter()
        .position(|case| case.when.iter().any(|when| when == value))
}

fn colors(value: ValueRef<'_>) -> impl Iterator<Item = i32> {
    let elements = match ValueView::of(value) {
        Ok(ValueView::Elements(elements)) => Some(elements),
        _ => None,
    };
    elements
        .into_iter()
        .flatten()
        .filter_map(|element| match ValueView::of(element.ok()?) {
            Ok(ValueView::Leaf(Leaf::Int(color))) => Some(color),
            _ => None,
        })
}

impl Evaluator<'_> {
    fn leaf(&self, kind: DataComponentType) -> Option<Leaf<'_>> {
        let value = Values::value(&self.stack, ComponentType(kind.id().number()))?;
        match ValueView::of(value) {
            Ok(ValueView::Leaf(leaf)) => Some(leaf),
            _ => None,
        }
    }

    fn trim_material(&self) -> Option<i32> {
        let value = Values::value(
            &self.stack,
            ComponentType(DataComponentType::Trim.id().number()),
        )?;
        let ValueView::Record(record) = ValueView::of(value).ok()? else {
            return None;
        };
        match ValueView::of(record.field(0).ok()?) {
            Ok(ValueView::Entry(EntryRef::Id(id))) => Some(id),
            _ => None,
        }
    }

    fn block_state_property(&self, name: &str) -> Option<&str> {
        let value = Values::value(
            &self.stack,
            ComponentType(DataComponentType::BlockState.id().number()),
        )?;
        let ValueView::Entries(entries) = ValueView::of(value).ok()? else {
            return None;
        };
        let mut found = None;
        for entry in entries {
            let (EntryKey::Value(key), value) = entry.ok()? else {
                return None;
            };
            let (ValueView::Leaf(Leaf::String(key)), ValueView::Leaf(Leaf::String(value))) =
                (ValueView::of(key).ok()?, ValueView::of(value).ok()?)
            else {
                return None;
            };
            if key == name {
                found = Some(value);
            }
        }
        found
    }

    fn firework_colors(&self) -> Option<impl Iterator<Item = i32>> {
        let value = Values::value(
            &self.stack,
            ComponentType(DataComponentType::FireworkExplosion.id().number()),
        )?;
        let ValueView::Record(record) = ValueView::of(value).ok()? else {
            return None;
        };
        Some(colors(record.field(1).ok()?))
    }

    fn lodestone_target(&self) -> Option<CompassTargetPos<'_>> {
        let value = Values::value(
            &self.stack,
            ComponentType(DataComponentType::LodestoneTracker.id().number()),
        )?;
        let ValueView::Record(record) = ValueView::of(value).ok()? else {
            return None;
        };
        let target = ValueView::optional(record.field(0).ok()?).ok()??;
        let ValueView::Record(global_pos) = ValueView::of(target).ok()? else {
            return None;
        };
        let ValueView::Leaf(Leaf::Name(dimension)) =
            ValueView::of(global_pos.field(0).ok()?).ok()?
        else {
            return None;
        };
        let ValueView::Leaf(Leaf::Position { x, y, z }) =
            ValueView::of(global_pos.field(1).ok()?).ok()?
        else {
            return None;
        };
        Some(CompassTargetPos {
            dimension: ResourceLocation::read(dimension).ok()?,
            pos: [x, y, z],
        })
    }

    #[must_use]
    pub fn condition(&self, property: &ConditionProperty) -> bool {
        match property {
            ConditionProperty::Damaged => self.stack.is_damaged(),
            ConditionProperty::Broken => self.stack.next_damage_will_break(),
            ConditionProperty::HasComponent {
                component,
                ignore_default,
            } => {
                if *ignore_default {
                    self.stack.has_non_default(*component)
                } else {
                    self.stack.has(*component)
                }
            }
            ConditionProperty::CustomModelData { index } => {
                let data: Option<CustomModelData<'_>> = Holds::get(&self.stack);
                data.and_then(|data| data.flag(*index)).unwrap_or(false)
            }
            ConditionProperty::Component(matches) => self.component_matches(matches),
            ConditionProperty::UsingItem
            | ConditionProperty::Selected
            | ConditionProperty::Carried
            | ConditionProperty::ExtendedView
            | ConditionProperty::KeybindDown { .. }
            | ConditionProperty::ViewEntity
            | ConditionProperty::FishingRodCast
            | ConditionProperty::BundleHasSelectedItem => false,
        }
    }

    fn component_matches(&self, matches: &ComponentMatches) -> bool {
        match matches.kind {
            ComponentKind::Component(component) => self.stack.has(component),
            ComponentKind::Predicate(_) => self
                .links
                .zip(matches.slot)
                .and_then(|(links, slot)| links.condition(slot))
                .is_some_and(|predicate| predicate.matches_stack(self.stack)),
        }
    }

    #[must_use]
    pub fn select(&self, switch: &SelectSwitch) -> Option<usize> {
        match switch {
            SelectSwitch::TrimMaterial { cases } => {
                let id = self.trim_material()?;
                let names = self.registries?.names_of(TRIM_MATERIAL.location())?;
                let name = names.get(usize::try_from(id).ok()?)?;
                cases
                    .iter()
                    .position(|case| case.when.iter().any(|key| key.location() == name))
            }
            SelectSwitch::DisplayContext { cases } => position(cases, &self.context.display),
            SelectSwitch::BlockState {
                block_state_property,
                cases,
            } => position(cases, self.block_state_property(block_state_property)?),
            SelectSwitch::ChargeType { cases } => position(cases, &self.stack.charge_type()),
            SelectSwitch::CustomModelData { index, cases } => {
                let data: CustomModelData<'_> = Holds::get(&self.stack)?;
                position(cases, data.string(*index)?)
            }
            SelectSwitch::Component(switch) => {
                let component = ComponentType(switch.component.id().number());
                let wire = Values::value(&self.stack, component)?;
                switch.cases.iter().position(|case| {
                    case.when
                        .iter()
                        .any(|when| self.case_matches(when, component, wire))
                })
            }
            SelectSwitch::ContextDimension { cases } => {
                let dimension = self.context.dimension?;
                cases
                    .iter()
                    .position(|case| case.when.iter().any(|key| key.location() == dimension))
            }
            SelectSwitch::MainHand { .. }
            | SelectSwitch::LocalTime { .. }
            | SelectSwitch::ContextEntityType { .. } => None,
        }
    }

    fn case_matches(
        &self,
        case: &ComponentCase,
        component: ComponentType,
        wire: ValueRef<'_>,
    ) -> bool {
        let case = match case.link {
            Link::Fixed => case,
            Link::Slot(slot) => match self.links.and_then(|links| links.get(slot)) {
                Some(linked) => linked,
                None => return false,
            },
            Link::Pending => return false,
        };
        case.wire.as_deref().is_some_and(|bytes| {
            ValueRef::new(&SHAPES, component, bytes)
                .is_some_and(|case| ValueView::same_saved(case, wire))
        })
    }

    #[must_use]
    pub fn range(&self, property: &RangeProperty) -> f32 {
        match property {
            RangeProperty::Damage { normalize } => scaled(
                *normalize,
                self.stack.damage_value() as f32,
                self.stack.max_damage() as f32,
            ),
            RangeProperty::Count { normalize } => scaled(
                *normalize,
                self.stack.count() as f32,
                self.stack.max_stack_size(),
            ),
            RangeProperty::CustomModelData { index } => {
                let data: Option<CustomModelData<'_>> = Holds::get(&self.stack);
                data.and_then(|data| data.float(*index)).unwrap_or(0.0)
            }
            RangeProperty::BundleFullness => self.stack.bundle_weight(),
            RangeProperty::Time { wobble, source } => {
                let Some(holder) = self.context.holder else {
                    return 0.0;
                };
                match (*source, *wobble) {
                    (TimeSource::Daytime, true) => holder.wobbled_daytime,
                    (TimeSource::Daytime, false) => holder.sun_angle_turns,
                    (TimeSource::MoonPhase, true) => holder.wobbled_moon_phase,
                    (TimeSource::MoonPhase, false) => holder.moon_phase_turns,
                    (TimeSource::Random, true) => holder.wobbled_time_random,
                    (TimeSource::Random, false) => holder.time_random,
                }
            }
            RangeProperty::Compass { wobble, target } => {
                let Some(holder) = self.context.holder else {
                    return 0.0;
                };
                let target_pos = match target {
                    CompassTarget::Spawn => holder.spawn,
                    CompassTarget::Recovery => holder.recovery,
                    CompassTarget::Lodestone => self.lodestone_target(),
                    CompassTarget::None => None,
                };
                let wobble = if *wobble { Wobble::On } else { Wobble::Off };
                match target_pos.filter(|pos| target_valid(self.context.dimension, &holder, *pos)) {
                    Some(pos) => valid_compass_angle(&holder, pos, wobble),
                    None => invalid_compass_angle(&holder, wobble),
                }
            }
            RangeProperty::Cooldown
            | RangeProperty::CrossbowPull
            | RangeProperty::UseDuration { .. }
            | RangeProperty::UseCycle { .. } => 0.0,
        }
    }

    #[must_use]
    pub fn tint(&self, source: &TintSource) -> u32 {
        match source {
            TintSource::Constant { value } => opaque(value.0),
            TintSource::Dye { default } => match self.leaf(DataComponentType::DyedColor) {
                Some(Leaf::Int(rgb)) => opaque(rgb),
                _ => default.0 as u32,
            },
            TintSource::Potion { default } => {
                let contents: Option<PotionContents<'_>> = Holds::get(&self.stack);
                opaque(contents.map_or(default.0, |contents| potion(contents, *default)))
            }
            TintSource::Firework { default } => {
                firework(self.firework_colors().into_iter().flatten(), *default)
            }
            TintSource::Grass {
                temperature,
                downfall,
            } => grass(self.grass_colormap, *temperature, *downfall),
            TintSource::CustomModelData { index, default } => {
                let data: Option<CustomModelData<'_>> = Holds::get(&self.stack);
                opaque(
                    data.and_then(|data| data.color(*index))
                        .unwrap_or(default.0),
                )
            }
            TintSource::Team { default } => opaque(default.0),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Wobble {
    On,
    Off,
}

fn target_valid(
    dimension: Option<ResourceLocation<'_>>,
    holder: &HolderContext<'_>,
    target: CompassTargetPos<'_>,
) -> bool {
    if Some(target.dimension) != dimension {
        return false;
    }
    let [bx, by, bz] = target.pos;
    let dx = f64::from(bx) + 0.5 - holder.position.x;
    let dy = f64::from(by) + 0.5 - holder.position.y;
    let dz = f64::from(bz) + 0.5 - holder.position.z;
    dx * dx + dy * dy + dz * dz >= f64::from(1.0e-5_f32)
}

fn valid_compass_angle(
    holder: &HolderContext<'_>,
    target: CompassTargetPos<'_>,
    wobble: Wobble,
) -> f32 {
    let [bx, _, bz] = target.pos;
    let az = (f64::atan2(
        f64::from(bz) + 0.5 - holder.position.z,
        f64::from(bx) + 0.5 - holder.position.x,
    ) / f64::from(core::f32::consts::TAU)) as f32;
    let yaw_turns = mod_pos(holder.yaw_deg / 360.0, 1.0);
    let raw = if holder.ticking == TickingState::Running {
        let aim = match wobble {
            Wobble::On => holder.wobbled_aim,
            Wobble::Off => 0.5 - (yaw_turns - 0.25),
        };
        az + aim
    } else {
        0.5 - (yaw_turns - 0.25 - az)
    };
    mod_pos(raw, 1.0)
}

fn invalid_compass_angle(holder: &HolderContext<'_>, wobble: Wobble) -> f32 {
    let base = match wobble {
        Wobble::On => holder.wobbled_spin,
        Wobble::Off => holder.compass_random,
    };
    let hash = holder.seed.wrapping_mul(1_327_217_883);
    let offset = (hash as f32) / 2_147_483_648.0;
    mod_pos(base + offset, 1.0)
}

#[must_use]
pub fn condition_reads_context(property: &ConditionProperty) -> bool {
    match property {
        ConditionProperty::Damaged
        | ConditionProperty::Broken
        | ConditionProperty::HasComponent { .. }
        | ConditionProperty::Component(_)
        | ConditionProperty::CustomModelData { .. } => false,
        ConditionProperty::UsingItem
        | ConditionProperty::Selected
        | ConditionProperty::Carried
        | ConditionProperty::ExtendedView
        | ConditionProperty::KeybindDown { .. }
        | ConditionProperty::ViewEntity
        | ConditionProperty::FishingRodCast
        | ConditionProperty::BundleHasSelectedItem => true,
    }
}

#[must_use]
pub fn select_reads_context(switch: &SelectSwitch) -> bool {
    match switch {
        SelectSwitch::TrimMaterial { .. }
        | SelectSwitch::DisplayContext { .. }
        | SelectSwitch::BlockState { .. }
        | SelectSwitch::ChargeType { .. }
        | SelectSwitch::CustomModelData { .. }
        | SelectSwitch::Component(_) => false,
        SelectSwitch::MainHand { .. }
        | SelectSwitch::LocalTime { .. }
        | SelectSwitch::ContextEntityType { .. }
        | SelectSwitch::ContextDimension { .. } => true,
    }
}

#[must_use]
pub fn range_reads_context(property: &RangeProperty) -> bool {
    match property {
        RangeProperty::Damage { .. }
        | RangeProperty::Count { .. }
        | RangeProperty::CustomModelData { .. }
        | RangeProperty::BundleFullness => false,
        RangeProperty::Cooldown
        | RangeProperty::CrossbowPull
        | RangeProperty::UseDuration { .. }
        | RangeProperty::UseCycle { .. }
        | RangeProperty::Time { .. }
        | RangeProperty::Compass { .. } => true,
    }
}

#[must_use]
pub fn tint_reads_context(source: &TintSource) -> bool {
    match source {
        TintSource::Constant { .. }
        | TintSource::Dye { .. }
        | TintSource::Potion { .. }
        | TintSource::Firework { .. }
        | TintSource::Grass { .. }
        | TintSource::CustomModelData { .. } => false,
        TintSource::Team { .. } => true,
    }
}
