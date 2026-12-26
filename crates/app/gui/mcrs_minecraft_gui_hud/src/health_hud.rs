use bevy::math::IVec2;
use bevy::prelude::*;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_client_player::{FoodLevel, HardcoreMode, LocalPlayerTick};
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_client_world::GuiTick;
use mcrs_minecraft_engine_damage::{DamageSet, Health, HurtTimers, player_max_health};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity_visual::SyncedData;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_gui_atlas::StitchRequests;
use mcrs_minecraft_mob_effect::ActiveEffects;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;

use mcrs_minecraft_gui_scene::GuiBand;
use mcrs_minecraft_gui_scene::GuiLayer;
use mcrs_minecraft_gui_scene::GuiPhase;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::QuadSink;
use mcrs_minecraft_gui_scene::gui_clock;
use mcrs_minecraft_gui_scene::layer_stale;
use mcrs_minecraft_gui_scene::sprite;
use mcrs_minecraft_gui_slots::redraws_on;

use crate::hud_visibility::{has_survival_hud, hud_blocked};
use mcrs_minecraft_client_session::HudVisibility;
use mcrs_minecraft_gui_screen::HidesHud;

pub(crate) const ICON: IVec2 = IVec2::splat(9);
const HALF_HOTBAR_WIDTH: i32 = 91;
const ROW_ZERO_ABOVE_BOTTOM: i32 = 39;
const ICON_STEP: i32 = 8;
const ICONS_PER_ROW: i32 = 10;
const HEALTH_PER_ROW: f32 = 20.0;
const ROW_HEIGHT_BASE: i32 = 12;
const MIN_ROW_HEIGHT: i32 = 3;
const SHAKE_HEALTH: i32 = 4;
const BLINK_DECREASE_TICKS: u64 = 20;
const BLINK_INCREASE_TICKS: u64 = 10;
const BLINK_PERIOD: u64 = 3;
const OLD_HEALTH_REFRESH_MS: u64 = 1000;
const REGENERATION_PERIOD_OFFSET: f32 = 5.0;
const REGENERATION_LIFT: i32 = 2;

type FillTable = [[[[&'static str; 2]; 2]; 2]; 4];

const FILLS: FillTable = [
    [
        [
            ["hud/heart/full", "hud/heart/half"],
            ["hud/heart/full_blinking", "hud/heart/half_blinking"],
        ],
        [
            ["hud/heart/hardcore_full", "hud/heart/hardcore_half"],
            [
                "hud/heart/hardcore_full_blinking",
                "hud/heart/hardcore_half_blinking",
            ],
        ],
    ],
    [
        [
            ["hud/heart/poisoned_full", "hud/heart/poisoned_half"],
            [
                "hud/heart/poisoned_full_blinking",
                "hud/heart/poisoned_half_blinking",
            ],
        ],
        [
            [
                "hud/heart/poisoned_hardcore_full",
                "hud/heart/poisoned_hardcore_half",
            ],
            [
                "hud/heart/poisoned_hardcore_full_blinking",
                "hud/heart/poisoned_hardcore_half_blinking",
            ],
        ],
    ],
    [
        [
            ["hud/heart/withered_full", "hud/heart/withered_half"],
            [
                "hud/heart/withered_full_blinking",
                "hud/heart/withered_half_blinking",
            ],
        ],
        [
            [
                "hud/heart/withered_hardcore_full",
                "hud/heart/withered_hardcore_half",
            ],
            [
                "hud/heart/withered_hardcore_full_blinking",
                "hud/heart/withered_hardcore_half_blinking",
            ],
        ],
    ],
    [
        [
            ["hud/heart/frozen_full", "hud/heart/frozen_half"],
            [
                "hud/heart/frozen_full_blinking",
                "hud/heart/frozen_half_blinking",
            ],
        ],
        [
            [
                "hud/heart/frozen_hardcore_full",
                "hud/heart/frozen_hardcore_half",
            ],
            [
                "hud/heart/frozen_hardcore_full_blinking",
                "hud/heart/frozen_hardcore_half_blinking",
            ],
        ],
    ],
];

const CONTAINERS: [[&str; 2]; 2] = [
    ["hud/heart/container", "hud/heart/container_blinking"],
    [
        "hud/heart/container_hardcore",
        "hud/heart/container_hardcore_blinking",
    ],
];

const ABSORBING: [[&str; 2]; 2] = [
    ["hud/heart/absorbing_full", "hud/heart/absorbing_half"],
    [
        "hud/heart/absorbing_hardcore_full",
        "hud/heart/absorbing_hardcore_half",
    ],
];

const FOOD: [[&str; 3]; 2] = [
    ["hud/food_empty", "hud/food_full", "hud/food_half"],
    [
        "hud/food_empty_hunger",
        "hud/food_full_hunger",
        "hud/food_half_hunger",
    ],
];

pub struct HealthHudPlugin;

impl Plugin for HealthHudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BlinkEnd>()
            .init_resource::<TickedHealth>()
            .init_resource::<OldHealth>()
            .init_resource::<RefreshTime>()
            .add_message::<BlinkStarted>();
        app.world_mut().spawn(HealthLayer);
        app.world_mut()
            .get_resource_or_init::<StitchRequests>()
            .extend(hud_sprites());
        app.add_systems(
            FixedUpdate,
            tick_health_hud
                .run_if(resource_changed::<GuiTick>.and_then(health_hud_behind))
                .after(LocalPlayerTick)
                .before(DamageSet::Count)
                .before(DamageSet::PlayerTick),
        );
        app.add_systems(
            PostUpdate,
            (
                refresh_old_health
                    .run_if(
                        resource_changed::<GuiTick>
                            .and_then(on_message::<BlinkStarted>.or_else(old_health_due)),
                    )
                    .before(project_survival_bars),
                project_survival_bars
                    .run_if(
                        redraws_on::<(HidesHud,)>
                            .or_else(resource_exists_and_changed::<HudVisibility>)
                            .or_else(resource_exists_and_changed::<BlinkEnd>)
                            .or_else(resource_exists_and_changed::<OldHealth>)
                            .or_else(
                                any_match_filter::<(
                                    With<LocalPlayer>,
                                    Or<(
                                        Changed<PlayerGameMode>,
                                        Changed<Health>,
                                        Changed<FoodLevel>,
                                        Changed<Attributes>,
                                        Changed<HardcoreMode>,
                                        Changed<SyncedData>,
                                        Changed<ActiveEffects>,
                                    )>,
                                )>,
                            )
                            .or_else(any_component_removed::<LocalPlayer>)
                            .or_else(any_component_removed::<PlayerGameMode>)
                            .or_else(any_component_removed::<Health>)
                            .or_else(any_component_removed::<FoodLevel>)
                            .or_else(any_component_removed::<Attributes>)
                            .or_else(any_component_removed::<HardcoreMode>)
                            .or_else(any_component_removed::<SyncedData>)
                            .or_else(any_component_removed::<ActiveEffects>),
                    )
                    .before(project_bars_frame),
                project_bars_frame
                    .run_if(
                        resource_changed::<GuiTick>
                            .or_else(any_match_filter::<Changed<SurvivalBars>>),
                    )
                    .before(draw_health_hud),
                draw_health_hud
                    .run_if(
                        layer_stale::<HealthLayer>()
                            .or_else(redraws_on::<(SurvivalBars, BarsFrame)>),
                    )
                    .in_set(GuiPhase::Draw),
            ),
        );
    }
}

#[derive(Component, Default)]
#[require(GuiLayer = GuiLayer::new(GuiBand::Hud, 0), SurvivalBars, BarsFrame)]
pub struct HealthLayer;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
enum SurvivalBars {
    #[default]
    Hidden,
    Shown(Bars),
}

impl SurvivalBars {
    fn frame(&self, tick: u64) -> BarsFrame {
        match self {
            Self::Hidden => BarsFrame::default(),
            Self::Shown(bars) => bars.frame(tick),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Bars {
    hearts: Hearts,
    food: Food,
}

impl Bars {
    fn frame(&self, tick: u64) -> BarsFrame {
        BarsFrame {
            hearts: self.hearts.frame(tick),
            food_shake: self.food.shakes(tick).then_some(tick),
        }
    }
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
struct BarsFrame {
    hearts: HeartsFrame,
    food_shake: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct HeartsFrame {
    blinking: BlinkForm,
    lifted: Option<i32>,
    shake: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct HudEffects {
    kind: HeartKind,
    regeneration: Regeneration,
    food: FoodKind,
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
struct BlinkEnd(u64);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
struct TickedHealth(i32);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
struct OldHealth(i32);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
struct RefreshTime {
    at_ms: u64,
}

#[derive(Message, Clone, Copy, Debug)]
struct BlinkStarted;

fn blink_length(health: i32, ticked_health: i32, hurt_cooldown: u8) -> Option<u64> {
    if hurt_cooldown == 0 {
        return None;
    }
    match health.cmp(&ticked_health) {
        core::cmp::Ordering::Less => Some(BLINK_DECREASE_TICKS),
        core::cmp::Ordering::Greater => Some(BLINK_INCREASE_TICKS),
        core::cmp::Ordering::Equal => None,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum HeartKind {
    #[default]
    Normal,
    Poisoned,
    Withered,
    Frozen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeartShape {
    Full,
    Half,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum BlinkForm {
    #[default]
    Plain,
    Blinking,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Regeneration {
    #[default]
    Off,
    On,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum FoodKind {
    #[default]
    Normal,
    Hunger,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Hearts {
    health: i32,
    max_health: f32,
    absorption: i32,
    old_health: i32,
    blink_end: u64,
    hardcore: HardcoreMode,
    kind: HeartKind,
    regeneration: Regeneration,
}

impl Hearts {
    fn health_limit(&self) -> f32 {
        self.max_health
            .clamp(0.0, max_health_limit())
            .max(self.old_health.max(self.health) as f32)
    }

    fn health_hearts(&self) -> i32 {
        (self.health_limit() / 2.0).ceil() as i32
    }

    fn lifted(&self, tick: u64) -> Option<i32> {
        if self.regeneration == Regeneration::Off {
            return None;
        }
        let period = (self.health_limit() + REGENERATION_PERIOD_OFFSET).ceil() as u64;
        i32::try_from(tick % period)
            .ok()
            .filter(|&index| index < self.health_hearts())
    }

    fn frame(&self, tick: u64) -> HeartsFrame {
        HeartsFrame {
            blinking: blink_phase(tick, self.blink_end),
            lifted: self.lifted(tick),
            shake: shakes(self.health, self.absorption).then_some(tick),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Saturation {
    Empty,
    Left,
}

impl Saturation {
    fn of(saturation: f32) -> Self {
        if saturation <= 0.0 {
            Self::Empty
        } else {
            Self::Left
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Food {
    points: i32,
    saturation: Saturation,
    kind: FoodKind,
}

impl Food {
    fn shakes(&self, tick: u64) -> bool {
        let period = (3 * u64::from(self.points.max(0).cast_unsigned())).saturating_add(1);
        self.saturation == Saturation::Empty && tick.is_multiple_of(period)
    }
}

fn of_kind(
    [normal, poisoned, withered, frozen]: FillTable,
    kind: HeartKind,
) -> [[[&'static str; 2]; 2]; 2] {
    match kind {
        HeartKind::Normal => normal,
        HeartKind::Poisoned => poisoned,
        HeartKind::Withered => withered,
        HeartKind::Frozen => frozen,
    }
}

fn of_hardcore<T>([off, on]: [T; 2], hardcore: HardcoreMode) -> T {
    match hardcore {
        HardcoreMode::Off => off,
        HardcoreMode::On => on,
    }
}

fn of_shape([full, half]: [&'static str; 2], shape: HeartShape) -> &'static str {
    match shape {
        HeartShape::Full => full,
        HeartShape::Half => half,
    }
}

fn of_form([plain, blinking]: [&'static str; 2], form: BlinkForm) -> &'static str {
    match form {
        BlinkForm::Plain => plain,
        BlinkForm::Blinking => blinking,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HeartSprites {
    container: &'static str,
    fill: [&'static str; 2],
    blink: [&'static str; 2],
    absorbing: [&'static str; 2],
}

fn heart_sprites(hearts: &Hearts, blinking: BlinkForm) -> HeartSprites {
    let hardcore = hearts.hardcore;
    let [fill, blink] = of_hardcore(of_kind(FILLS, hearts.kind), hardcore);
    HeartSprites {
        container: of_form(of_hardcore(CONTAINERS, hardcore), blinking),
        fill,
        blink,
        absorbing: if hearts.kind == HeartKind::Withered {
            fill
        } else {
            of_hardcore(ABSORBING, hardcore)
        },
    }
}

fn hud_sprites() -> impl Iterator<Item = &'static str> {
    FILLS
        .into_iter()
        .flatten()
        .flatten()
        .flatten()
        .chain(CONTAINERS.into_iter().flatten())
        .chain(ABSORBING.into_iter().flatten())
        .chain(FOOD.into_iter().flatten())
}

fn hud_effects(synced: Option<&SyncedData>, effects: Option<&ActiveEffects>) -> HudEffects {
    let has = |kind| effects.is_some_and(|effects| effects.contains(kind));
    let kind = if has(MobEffect::Poison) {
        HeartKind::Poisoned
    } else if has(MobEffect::Wither) {
        HeartKind::Withered
    } else if synced.is_some_and(SyncedData::is_fully_frozen) {
        HeartKind::Frozen
    } else {
        HeartKind::Normal
    };
    let regeneration = if has(MobEffect::Regeneration) {
        Regeneration::On
    } else {
        Regeneration::Off
    };
    let food = if has(MobEffect::Hunger) {
        FoodKind::Hunger
    } else {
        FoodKind::Normal
    };
    HudEffects {
        kind,
        regeneration,
        food,
    }
}

const fn shape_for(points: i32, total: i32) -> HeartShape {
    if points + 1 == total {
        HeartShape::Half
    } else {
        HeartShape::Full
    }
}

const fn blink_phase(tick: u64, blink_end: u64) -> BlinkForm {
    if blink_end > tick && ((blink_end - tick) / BLINK_PERIOD) % 2 == 1 {
        BlinkForm::Blinking
    } else {
        BlinkForm::Plain
    }
}

fn health_hud_behind(player: Query<&Health, With<LocalPlayer>>, ticked: Res<TickedHealth>) -> bool {
    player
        .single()
        .is_ok_and(|health| ceil_health(health.state().health) != ticked.0)
}

fn tick_health_hud(
    player: Query<(&Health, &HurtTimers), With<LocalPlayer>>,
    ticks: Res<GuiTick>,
    mut blink_end: ResMut<BlinkEnd>,
    mut ticked: ResMut<TickedHealth>,
    mut started: MessageWriter<BlinkStarted>,
) {
    let Ok((health, timers)) = player.single() else {
        return;
    };
    let health = ceil_health(health.state().health);
    let length = blink_length(health, ticked.0, timers.state().damage_cooldown);
    ticked.set_if_neq(TickedHealth(health));
    if let Some(length) = length {
        started.write(BlinkStarted);
        blink_end.set_if_neq(BlinkEnd(ticks.0.saturating_add(length)));
    }
}

fn old_health_due(time: Res<Time<Real>>, refresh: Res<RefreshTime>) -> bool {
    gui_clock(&time).saturating_sub(refresh.at_ms) > OLD_HEALTH_REFRESH_MS
}

fn refresh_old_health(
    mut started: MessageReader<BlinkStarted>,
    time: Res<Time<Real>>,
    ticked: Res<TickedHealth>,
    mut old: ResMut<OldHealth>,
    mut refresh: ResMut<RefreshTime>,
) {
    if started.is_empty() {
        old.set_if_neq(OldHealth(ticked.0));
    } else {
        started.clear();
    }
    refresh.set_if_neq(RefreshTime {
        at_ms: gui_clock(&time),
    });
}

fn project_survival_bars(
    player: Query<
        (
            &PlayerGameMode,
            &Health,
            &FoodLevel,
            Option<&Attributes>,
            Option<&HardcoreMode>,
            Option<&SyncedData>,
            Option<&ActiveEffects>,
        ),
        With<LocalPlayer>,
    >,
    hides_hud: Query<(), With<HidesHud>>,
    hud: Option<Res<HudVisibility>>,
    blink_end: Res<BlinkEnd>,
    old: Res<OldHealth>,
    mut bars: Single<&mut SurvivalBars, With<HealthLayer>>,
) {
    let next = match player.single() {
        Ok((mode, health, food, attributes, hardcore, synced, effects))
            if has_survival_hud(mode.0) && !hud_blocked(hud.as_deref(), &hides_hud) =>
        {
            let state = health.state();
            let effects = hud_effects(synced, effects);
            SurvivalBars::Shown(Bars {
                hearts: Hearts {
                    health: ceil_health(state.health),
                    max_health: player_max_health(attributes),
                    absorption: ceil_absorption(state.absorption),
                    old_health: old.0,
                    blink_end: blink_end.0,
                    hardcore: hardcore.copied().unwrap_or_default(),
                    kind: effects.kind,
                    regeneration: effects.regeneration,
                },
                food: Food {
                    points: food.food,
                    saturation: Saturation::of(food.saturation),
                    kind: effects.food,
                },
            })
        }
        _ => SurvivalBars::Hidden,
    };
    bars.set_if_neq(next);
}

fn project_bars_frame(
    ticks: Res<GuiTick>,
    layer: Single<(&SurvivalBars, &mut BarsFrame), With<HealthLayer>>,
) {
    let (bars, mut frame) = layer.into_inner();
    frame.set_if_neq(bars.frame(ticks.0));
}

fn draw_health_hud(
    size: Res<GuiSize>,
    layer: Single<(&mut GuiLayer, &SurvivalBars, &BarsFrame), With<HealthLayer>>,
) {
    let (mut layer, bars, frame) = layer.into_inner();
    let mut out = layer.redraw();
    if let SurvivalBars::Shown(bars) = bars {
        push_hearts(&bars.hearts, frame.hearts, *size, &mut out);
        push_food_bar(bars.food, frame.food_shake, *size, &mut out);
    }
}

fn push_hearts(hearts: &Hearts, frame: HeartsFrame, size: GuiSize, quads: &mut impl QuadSink) {
    let blinking = frame.blinking;
    let sprites = heart_sprites(hearts, blinking);
    let Hearts {
        health,
        absorption,
        old_health,
        ..
    } = *hearts;
    let health_hearts = hearts.health_hearts();
    let absorption_hearts = (absorption as f32 / 2.0).ceil() as i32;
    let total_hearts = health_hearts.saturating_add(absorption_hearts);
    let rows = ((hearts.health_limit() + absorption as f32) / HEALTH_PER_ROW).ceil() as i32;
    let row_height = (ROW_HEIGHT_BASE - rows).max(MIN_ROW_HEIGHT);
    let left = (size.width >> 1) - HALF_HOTBAR_WIDTH;
    let bottom = size.height - ROW_ZERO_ABOVE_BOTTOM;
    for index in (0..total_hearts).rev() {
        let shake = frame.shake.map_or(0, |tick| shake(tick, index));
        let lift = if frame.lifted == Some(index) {
            REGENERATION_LIFT
        } else {
            0
        };
        let at = IVec2::new(
            left + ICON_STEP * (index % ICONS_PER_ROW),
            bottom - row_height * (index / ICONS_PER_ROW) + shake - lift,
        );
        quads.push(sprite(at, ICON, sprites.container));
        if index >= health_hearts {
            let absorbed_points = 2 * (index - health_hearts);
            if absorbed_points < absorption {
                let shape = shape_for(absorbed_points, absorption);
                quads.push(sprite(at, ICON, of_shape(sprites.absorbing, shape)));
            }
        }
        let points = 2 * index;
        if blinking == BlinkForm::Blinking && points < old_health {
            let shape = shape_for(points, old_health);
            quads.push(sprite(at, ICON, of_shape(sprites.blink, shape)));
        }
        if points < health {
            let shape = shape_for(points, health);
            quads.push(sprite(at, ICON, of_shape(sprites.fill, shape)));
        }
    }
}

pub(crate) const fn food_column(size: GuiSize, index: i32) -> i32 {
    (size.width >> 1) + HALF_HOTBAR_WIDTH - ICON.x - ICON_STEP * index
}

fn push_food_bar(food: Food, shake: Option<u64>, size: GuiSize, quads: &mut impl QuadSink) {
    let [empty, full, half] = match food.kind {
        FoodKind::Normal => FOOD[0],
        FoodKind::Hunger => FOOD[1],
    };
    let top = size.height - ROW_ZERO_ABOVE_BOTTOM;
    for index in 0..ICONS_PER_ROW {
        let offset = shake.map_or(0, |tick| food_shake(tick, index));
        let at = IVec2::new(food_column(size, index), top + offset);
        quads.push(sprite(at, ICON, empty));
        let points = 2 * index + 1;
        if points < food.points {
            quads.push(sprite(at, ICON, full));
        } else if points == food.points {
            quads.push(sprite(at, ICON, half));
        }
    }
}

fn max_health_limit() -> f32 {
    Attribute::MaxHealth.definition().range.max as f32
}

fn max_absorption_limit() -> f32 {
    Attribute::MaxAbsorption.definition().range.max as f32
}

fn ceil_health(health: f32) -> i32 {
    health.ceil().clamp(0.0, max_health_limit()) as i32
}

fn ceil_absorption(absorption: f32) -> i32 {
    absorption.ceil().clamp(0.0, max_absorption_limit()) as i32
}

fn shakes(health: i32, absorption: i32) -> bool {
    health.saturating_add(absorption) <= SHAKE_HEALTH
}

fn hash_icon(tick: u64, index: i32) -> u32 {
    let mut mixed =
        (tick as u32).wrapping_mul(0x9E37_79B9) ^ index.cast_unsigned().wrapping_mul(0x85EB_CA6B);
    mixed ^= mixed >> 16;
    mixed = mixed.wrapping_mul(0x7FEB_352D);
    mixed ^= mixed >> 15;
    mixed
}

pub(crate) fn shake(tick: u64, index: i32) -> i32 {
    i32::from(hash_icon(tick, index) & 1 == 1)
}

fn food_shake(tick: u64, icon: i32) -> i32 {
    (hash_icon(tick, icon) % 3) as i32 - 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::time::Duration;
    use mcrs_minecraft_engine_damage::{
        HealthRequest, HealthRequestPlugin, InitialHealth, spawn_health,
    };
    use mcrs_minecraft_game_mode::GameMode;
    use mcrs_minecraft_gui_fixtures::gui_test_app::layer_quads;
    use mcrs_minecraft_gui_scene::GuiQuad;
    use mcrs_minecraft_mob_effect::{Effect, EffectDuration, EffectFlags};

    #[derive(Clone, Copy)]
    enum Bar {
        Hearts(Hearts, u64),
        Food(Food, u64),
    }

    struct Case {
        bar: Bar,
        width: i32,
        height: i32,
        count: usize,
        first: &'static [(i32, i32, &'static str)],
    }

    const fn hearts(health: i32, max_health: f32, hardcore: HardcoreMode) -> Bar {
        Bar::Hearts(
            Hearts {
                health,
                max_health,
                hardcore,
                ..BASE_HEARTS
            },
            0,
        )
    }

    const fn absorbed(health: i32, absorption: i32) -> Bar {
        Bar::Hearts(
            Hearts {
                health,
                max_health: health as f32,
                absorption,
                ..BASE_HEARTS
            },
            0,
        )
    }

    const fn food_of(points: i32, saturation: Saturation, kind: FoodKind) -> Food {
        Food {
            points,
            saturation,
            kind,
        }
    }

    const fn steady_food(points: i32, kind: FoodKind) -> Bar {
        Bar::Food(food_of(points, Saturation::Left, kind), 0)
    }

    fn draw_bar(bar: Bar, width: i32, height: i32) -> Vec<(i32, i32, &'static str)> {
        let size = GuiSize {
            width,
            height,
            scale: 1,
            framebuffer: UVec2::new(width.unsigned_abs(), height.unsigned_abs()),
        };
        let mut quads = Vec::new();
        match bar {
            Bar::Hearts(hearts, tick) => {
                push_hearts(&hearts, hearts.frame(tick), size, &mut quads);
            }
            Bar::Food(food, tick) => {
                let shake = food.shakes(tick).then_some(tick);
                push_food_bar(food, shake, size, &mut quads);
            }
        }
        quads
            .iter()
            .filter_map(|quad| match *quad {
                GuiQuad::Sprite { rect, region, .. } if rect.size() == ICON => {
                    Some((rect.min.x, rect.min.y, region))
                }
                _ => None,
            })
            .collect()
    }

    const BASE_HEARTS: Hearts = Hearts {
        health: 0,
        max_health: 20.0,
        absorption: 0,
        old_health: 0,
        blink_end: 0,
        hardcore: HardcoreMode::Off,
        kind: HeartKind::Normal,
        regeneration: Regeneration::Off,
    };

    const FULL_FOOD: FoodLevel = FoodLevel {
        food: 20,
        saturation: 5.0,
    };

    fn hud_app<M>(
        plugins: impl bevy::app::Plugins<M>,
        initial: InitialHealth,
        food: FoodLevel,
    ) -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .init_resource::<GuiTick>()
            .insert_resource(GuiSize::of(UVec2::new(480, 270), 1))
            .add_plugins(plugins);
        if !app.is_plugin_added::<HealthRequestPlugin>() {
            app.add_plugins(HealthRequestPlugin);
        }
        app.add_plugins(HealthHudPlugin);
        let player = app
            .world_mut()
            .spawn((LocalPlayer, PlayerGameMode(GameMode::Survival), food))
            .id();
        let world = app.world_mut();
        spawn_health(world.commands().entity(player), initial);
        world.flush();
        (app, player)
    }

    fn ys_of(app: &mut App, region: &str) -> Vec<i32> {
        layer_quads::<HealthLayer>(app)
            .iter()
            .filter_map(|q| match q {
                GuiQuad::Sprite {
                    rect, region: r, ..
                } if *r == region => Some(rect.min.y),
                _ => None,
            })
            .collect()
    }

    fn layer_changed(app: &mut App) -> bevy::ecs::change_detection::Tick {
        app.world_mut()
            .query_filtered::<Ref<GuiLayer>, With<HealthLayer>>()
            .single(app.world())
            .unwrap()
            .last_changed()
    }

    const CASES: [Case; 12] = [
        Case {
            bar: hearts(7, 8.0, HardcoreMode::Off),
            width: 480,
            height: 270,
            count: 8,
            first: &[
                (173, 231, "hud/heart/container"),
                (173, 231, "hud/heart/half"),
                (165, 231, "hud/heart/container"),
                (165, 231, "hud/heart/full"),
                (157, 231, "hud/heart/container"),
                (157, 231, "hud/heart/full"),
                (149, 231, "hud/heart/container"),
                (149, 231, "hud/heart/full"),
            ],
        },
        Case {
            bar: hearts(5, 7.0, HardcoreMode::On),
            width: 479,
            height: 260,
            count: 7,
            first: &[
                (172, 221, "hud/heart/container_hardcore"),
                (164, 221, "hud/heart/container_hardcore"),
                (164, 221, "hud/heart/hardcore_half"),
                (156, 221, "hud/heart/container_hardcore"),
                (156, 221, "hud/heart/hardcore_full"),
                (148, 221, "hud/heart/container_hardcore"),
                (148, 221, "hud/heart/hardcore_full"),
            ],
        },
        Case {
            bar: hearts(22, 22.0, HardcoreMode::Off),
            width: 480,
            height: 270,
            count: 22,
            first: &[
                (149, 221, "hud/heart/container"),
                (149, 221, "hud/heart/full"),
                (221, 231, "hud/heart/container"),
                (221, 231, "hud/heart/full"),
            ],
        },
        Case {
            bar: hearts(22, 2.0, HardcoreMode::Off),
            width: 480,
            height: 270,
            count: 22,
            first: &[
                (149, 221, "hud/heart/container"),
                (149, 221, "hud/heart/full"),
            ],
        },
        Case {
            bar: hearts(200, 200.0, HardcoreMode::Off),
            width: 480,
            height: 270,
            count: 200,
            first: &[
                (221, 204, "hud/heart/container"),
                (221, 204, "hud/heart/full"),
            ],
        },
        Case {
            bar: absorbed(20, 4),
            width: 480,
            height: 270,
            count: 24,
            first: &[
                (157, 221, "hud/heart/container"),
                (157, 221, "hud/heart/absorbing_full"),
            ],
        },
        Case {
            bar: absorbed(19, 1),
            width: 480,
            height: 270,
            count: 22,
            first: &[
                (149, 220, "hud/heart/container"),
                (149, 220, "hud/heart/absorbing_half"),
            ],
        },
        Case {
            bar: absorbed(20, 20),
            width: 480,
            height: 270,
            count: 40,
            first: &[
                (221, 221, "hud/heart/container"),
                (221, 221, "hud/heart/absorbing_full"),
            ],
        },
        Case {
            bar: absorbed(160, 20),
            width: 480,
            height: 270,
            count: 180,
            first: &[
                (221, 207, "hud/heart/container"),
                (221, 207, "hud/heart/absorbing_full"),
            ],
        },
        Case {
            bar: steady_food(7, FoodKind::Normal),
            width: 480,
            height: 270,
            count: 14,
            first: &[
                (322, 231, "hud/food_empty"),
                (322, 231, "hud/food_full"),
                (314, 231, "hud/food_empty"),
                (314, 231, "hud/food_full"),
                (306, 231, "hud/food_empty"),
                (306, 231, "hud/food_full"),
                (298, 231, "hud/food_empty"),
                (298, 231, "hud/food_half"),
                (290, 231, "hud/food_empty"),
            ],
        },
        Case {
            bar: steady_food(0, FoodKind::Normal),
            width: 481,
            height: 270,
            count: 10,
            first: &[(322, 231, "hud/food_empty"), (314, 231, "hud/food_empty")],
        },
        Case {
            bar: steady_food(7, FoodKind::Hunger),
            width: 480,
            height: 270,
            count: 14,
            first: &[
                (322, 231, "hud/food_empty_hunger"),
                (322, 231, "hud/food_full_hunger"),
                (314, 231, "hud/food_empty_hunger"),
                (314, 231, "hud/food_full_hunger"),
                (306, 231, "hud/food_empty_hunger"),
                (306, 231, "hud/food_full_hunger"),
                (298, 231, "hud/food_empty_hunger"),
                (298, 231, "hud/food_half_hunger"),
                (290, 231, "hud/food_empty_hunger"),
            ],
        },
    ];

    #[test]
    fn chh_cnt_and_chh_src_003_and_chh_food_hearts_and_food_follow_the_layout() {
        for (number, case) in CASES.iter().enumerate() {
            let drawn = draw_bar(case.bar, case.width, case.height);
            assert_eq!(drawn.len(), case.count, "case {number}");
            assert_eq!(
                drawn.get(..case.first.len()),
                Some(case.first),
                "case {number}"
            );
        }
    }

    #[test]
    fn chh_spr_001_002_heart_kind_hardcore_and_absorption_fill_variants() {
        let cases = [
            (
                HeartKind::Normal,
                HardcoreMode::Off,
                "hud/heart/container_blinking",
                &[
                    "hud/heart/absorbing_full",
                    "hud/heart/half_blinking",
                    "hud/heart/half",
                    "hud/heart/full_blinking",
                    "hud/heart/full",
                ][..],
            ),
            (
                HeartKind::Frozen,
                HardcoreMode::On,
                "hud/heart/container_hardcore_blinking",
                &[
                    "hud/heart/absorbing_hardcore_full",
                    "hud/heart/frozen_hardcore_half_blinking",
                    "hud/heart/frozen_hardcore_half",
                    "hud/heart/frozen_hardcore_full_blinking",
                    "hud/heart/frozen_hardcore_full",
                ][..],
            ),
            (
                HeartKind::Poisoned,
                HardcoreMode::Off,
                "hud/heart/container_blinking",
                &[
                    "hud/heart/absorbing_full",
                    "hud/heart/poisoned_half_blinking",
                    "hud/heart/poisoned_half",
                    "hud/heart/poisoned_full_blinking",
                    "hud/heart/poisoned_full",
                ][..],
            ),
            (
                HeartKind::Poisoned,
                HardcoreMode::On,
                "hud/heart/container_hardcore_blinking",
                &[
                    "hud/heart/absorbing_hardcore_full",
                    "hud/heart/poisoned_hardcore_half_blinking",
                    "hud/heart/poisoned_hardcore_half",
                    "hud/heart/poisoned_hardcore_full_blinking",
                    "hud/heart/poisoned_hardcore_full",
                ][..],
            ),
            (
                HeartKind::Withered,
                HardcoreMode::Off,
                "hud/heart/container_blinking",
                &[
                    "hud/heart/withered_full",
                    "hud/heart/withered_half_blinking",
                    "hud/heart/withered_half",
                    "hud/heart/withered_full_blinking",
                    "hud/heart/withered_full",
                ][..],
            ),
            (
                HeartKind::Withered,
                HardcoreMode::On,
                "hud/heart/container_hardcore_blinking",
                &[
                    "hud/heart/withered_hardcore_full",
                    "hud/heart/withered_hardcore_half_blinking",
                    "hud/heart/withered_hardcore_half",
                    "hud/heart/withered_hardcore_full_blinking",
                    "hud/heart/withered_hardcore_full",
                ][..],
            ),
        ];
        for (kind, hardcore, container, fills) in cases {
            let hearts = Hearts {
                health: 3,
                max_health: 4.0,
                absorption: 2,
                old_health: 3,
                blink_end: BLINK_PERIOD,
                hardcore,
                kind,
                ..BASE_HEARTS
            };
            let drawn = draw_bar(Bar::Hearts(hearts, 0), 480, 270);
            let drawn: (Vec<_>, Vec<_>) = drawn
                .iter()
                .map(|quad| quad.2)
                .partition(|&name| name == container);
            assert_eq!(
                drawn,
                (vec![container; 3], fills.to_vec()),
                "{kind:?} {hardcore:?}"
            );
        }
    }

    #[test]
    fn chh_blk_002_003_and_chh_draw_001_002_blink_phases_and_layers() {
        for (health, ticked_health, hurt_cooldown, want) in [
            (13, 20, 20, Some(20)),
            (16, 13, 10, Some(10)),
            (13, 13, 19, None),
            (12, 20, 0, None),
        ] {
            assert_eq!(blink_length(health, ticked_health, hurt_cooldown), want);
        }
        let flashes = |len: u64| -> Vec<u64> {
            (1..=len)
                .filter(|q| blink_phase(len - q, len) == BlinkForm::Blinking)
                .collect()
        };
        assert_eq!(flashes(20), vec![3, 4, 5, 9, 10, 11, 15, 16, 17]);
        assert_eq!(flashes(10), vec![3, 4, 5, 9, 10]);
        let drawn = draw_bar(
            Bar::Hearts(
                Hearts {
                    health: 13,
                    old_health: 20,
                    blink_end: 5 + BLINK_PERIOD,
                    ..BASE_HEARTS
                },
                5,
            ),
            480,
            270,
        );
        assert_eq!(
            &drawn[0..9],
            &[
                (221, 231, "hud/heart/container_blinking"),
                (221, 231, "hud/heart/full_blinking"),
                (213, 231, "hud/heart/container_blinking"),
                (213, 231, "hud/heart/full_blinking"),
                (205, 231, "hud/heart/container_blinking"),
                (205, 231, "hud/heart/full_blinking"),
                (197, 231, "hud/heart/container_blinking"),
                (197, 231, "hud/heart/full_blinking"),
                (197, 231, "hud/heart/half"),
            ]
        );
    }

    #[test]
    fn chh_food_003_food_bar_shakes_when_saturation_is_empty() {
        let [saturated, empty, full] = [
            (0, Saturation::Left),
            (0, Saturation::Empty),
            (20, Saturation::Empty),
        ]
        .map(|(points, saturation)| food_of(points, saturation, FoodKind::Normal));
        assert!(!saturated.shakes(0));
        assert!((0..4).all(|tick| empty.shakes(tick)));
        assert_eq!(
            [0, 1, 60, 61].map(|tick| full.shakes(tick)),
            [true, false, false, true]
        );
        let steady = draw_bar(Bar::Food(full, 1), 480, 270);
        assert!(steady.iter().all(|q| q.1 == 231));
        let shaking = draw_bar(Bar::Food(empty, 0), 480, 270);
        assert!(shaking.iter().all(|q| (230..=232).contains(&q.1)));
        assert!(shaking.iter().any(|q| q.1 != 231));
    }

    const HUNGRY: FoodLevel = FoodLevel {
        food: 20,
        saturation: 0.0,
    };

    fn redraws_at(app: &mut App, tick: u64) -> bool {
        let drawn = layer_changed(app);
        app.world_mut().resource_mut::<GuiTick>().0 = tick;
        app.world_mut().run_schedule(PostUpdate);
        layer_changed(app) != drawn
    }

    #[test]
    fn chh_mov_and_chh_blk_and_chh_food_003_a_tick_redraws_only_a_new_frame() {
        let rows = [
            (20.0, 0.0, FULL_FOOD, 0, [0, 1], false, "steady"),
            (1.5, 2.0, FULL_FOOD, 0, [0, 1], true, "hearts shake at 4"),
            (1.5, 3.0, FULL_FOOD, 0, [0, 1], false, "no shake at 5"),
            (20.0, 0.0, FULL_FOOD, 6, [0, 1], true, "a flash starts"),
            (20.0, 0.0, FULL_FOOD, 6, [1, 2], false, "a flash goes on"),
            (20.0, 0.0, FULL_FOOD, 6, [3, 4], true, "a flash ends"),
            (20.0, 0.0, FULL_FOOD, 6, [4, 5], false, "after a flash"),
            (20.0, 0.0, HUNGRY, 0, [60, 61], true, "the food shakes"),
            (20.0, 0.0, HUNGRY, 0, [61, 63], true, "the food returns"),
            (20.0, 0.0, HUNGRY, 0, [63, 64], false, "steady food"),
        ];
        for (health, absorption, food, blink_end, [from, to], expected, name) in rows {
            let (mut app, _) = hud_app(
                (),
                InitialHealth {
                    absorption,
                    ..InitialHealth::new(health)
                },
                food,
            );
            app.world_mut().resource_mut::<BlinkEnd>().0 = blink_end;
            for _ in 0..5 {
                redraws_at(&mut app, from);
            }
            assert_eq!(redraws_at(&mut app, to), expected, "{name}");
        }
    }

    #[derive(Clone, Copy)]
    enum Write {
        Set(f32),
        Received(f32),
        Cooldown(u8),
        Absorption(f32),
        Freeze(i32),
    }

    fn run_frame(app: &mut App, player: Entity, elapsed_ms: u64, ticks: u8, writes: &[Write]) {
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .update_with_duration(Duration::from_millis(elapsed_ms));
        app.world_mut().run_schedule(First);
        for _ in 0..ticks {
            app.world_mut().run_schedule(bevy::app::FixedMain);
        }
        for &write in writes {
            let request = match write {
                Write::Set(health) => HealthRequest::set(player, health),
                Write::Received(health) => HealthRequest::received(player, health),
                Write::Cooldown(ticks) => HealthRequest::set_damage_cooldown(player, ticks),
                Write::Absorption(absorption) => HealthRequest::set_absorption(player, absorption),
                Write::Freeze(ticks_frozen) => {
                    app.world_mut().entity_mut(player).insert(SyncedData {
                        ticks_frozen,
                        ..SyncedData::default()
                    });
                    continue;
                }
            };
            app.world_mut().write_message(request);
        }
        app.world_mut().run_schedule(Update);
        app.world_mut().run_schedule(PostUpdate);
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Seen {
        blink_end: u64,
        old_health: i32,
        hurt_cooldown: u8,
        containers: BlinkForm,
    }

    struct Frame {
        at_ms: u64,
        ticks: u8,
        writes: &'static [Write],
        want: Seen,
        name: &'static str,
    }

    const fn frame(
        at_ms: u64,
        ticks: u8,
        writes: &'static [Write],
        (blink_end, old_health, hurt_cooldown, containers): (u64, i32, u8, BlinkForm),
        name: &'static str,
    ) -> Frame {
        Frame {
            at_ms,
            ticks,
            writes,
            want: Seen {
                blink_end,
                old_health,
                hurt_cooldown,
                containers,
            },
            name,
        }
    }

    const PLAIN: BlinkForm = BlinkForm::Plain;

    const FRAMES: [Frame; 14] = [
        frame(
            500,
            1,
            &[],
            (0, 0, 0, PLAIN),
            "the old health waits for the refresh",
        ),
        frame(1001, 1, &[], (0, 20, 0, PLAIN), "the first refresh"),
        frame(2002, 1, &[], (0, 20, 0, PLAIN), "a steady refresh"),
        frame(
            2500,
            1,
            &[Write::Set(13.0)],
            (0, 20, 0, PLAIN),
            "a change with no cooldown waits for the refresh",
        ),
        frame(2600, 1, &[], (0, 20, 0, PLAIN), "the tick of the change"),
        frame(
            3003,
            1,
            &[],
            (0, 13, 0, PLAIN),
            "the refresh after the change",
        ),
        frame(
            3100,
            1,
            &[Write::Received(9.0)],
            (0, 13, 20, PLAIN),
            "a loss",
        ),
        frame(
            3200,
            2,
            &[],
            (28, 13, 18, PLAIN),
            "the blink starts in the first tick of a frame",
        ),
        frame(3300, 4, &[], (28, 13, 14, BlinkForm::Blinking), "a flash"),
        frame(3400, 1, &[], (28, 13, 13, PLAIN), "between two flashes"),
        frame(
            3500,
            1,
            &[Write::Set(8.0), Write::Cooldown(1)],
            (28, 13, 1, PLAIN),
            "a loss with one tick of cooldown",
        ),
        frame(
            3600,
            1,
            &[],
            (36, 13, 0, PLAIN),
            "the HUD reads the cooldown before the count-down",
        ),
        frame(
            4500,
            1,
            &[],
            (36, 13, 0, PLAIN),
            "the old health waits 1000 ms after the start of a blink",
        ),
        frame(
            4601,
            1,
            &[],
            (36, 8, 0, PLAIN),
            "the refresh after the blink",
        ),
    ];

    #[test]
    fn chh_blk_and_mov_the_app_blinks_on_the_shared_hurt_timer_and_shakes() {
        use mcrs_minecraft_client_player::ClientPlayerPlugin;
        use mcrs_minecraft_client_world::GuiTickPlugin;

        let (mut app, player) = hud_app(
            (ClientPlayerPlugin, GuiTickPlugin),
            InitialHealth::new(20.0),
            FULL_FOOD,
        );
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .update_with_duration(Duration::ZERO);
        let mut elapsed = 0;
        for frame in FRAMES {
            run_frame(
                &mut app,
                player,
                frame.at_ms - elapsed,
                frame.ticks,
                frame.writes,
            );
            elapsed = frame.at_ms;
            let seen = Seen {
                blink_end: app.world().resource::<BlinkEnd>().0,
                old_health: app.world().resource::<OldHealth>().0,
                hurt_cooldown: app
                    .world()
                    .get::<HurtTimers>(player)
                    .unwrap()
                    .state()
                    .damage_cooldown,
                containers: if ys_of(&mut app, "hud/heart/container_blinking").is_empty() {
                    BlinkForm::Plain
                } else {
                    BlinkForm::Blinking
                },
            };
            assert_eq!(seen, frame.want, "{}", frame.name);
        }
        run_frame(
            &mut app,
            player,
            100,
            20,
            &[Write::Set(2.0), Write::Absorption(2.0)],
        );
        assert!(
            ys_of(&mut app, "hud/heart/container")
                .iter()
                .any(|&y| y == 232 || y == 222)
        );
        run_frame(&mut app, player, 100, 1, &[Write::Absorption(3.0)]);
        assert!(
            ys_of(&mut app, "hud/heart/container")
                .iter()
                .all(|&y| y == 231 || y == 221)
        );
        for _ in 0..5 {
            run_frame(&mut app, player, 100, 0, &[]);
        }
        assert!(ys_of(&mut app, "hud/heart/frozen_full").is_empty());
        run_frame(&mut app, player, 100, 0, &[Write::Freeze(140)]);
        assert!(
            !ys_of(&mut app, "hud/heart/frozen_full").is_empty(),
            "a freeze between two ticks shows in the same frame"
        );
    }

    fn effects_with(entries: &[(MobEffect, EffectDuration)]) -> ActiveEffects {
        let mut active = ActiveEffects::default();
        for &(kind, duration) in entries {
            active.replace(Effect::new(kind, 0, duration, EffectFlags::default()));
        }
        active
    }

    #[test]
    fn chh_src_005_and_spr_001_hud_effects_priority_and_durations() {
        use EffectDuration::{Infinite, Ticks};
        use MobEffect::{Hunger, Poison, Regeneration as Regen, Wither};
        let of_kind = |kind| HudEffects {
            kind,
            ..HudEffects::default()
        };
        let cases = [
            (
                Some(140),
                &[
                    (Poison, Ticks(10)),
                    (Wither, Ticks(10)),
                    (Regen, Ticks(10)),
                    (Hunger, Infinite),
                ][..],
                HudEffects {
                    kind: HeartKind::Poisoned,
                    regeneration: Regeneration::On,
                    food: FoodKind::Hunger,
                },
            ),
            (
                Some(140),
                &[(Wither, Ticks(10))][..],
                of_kind(HeartKind::Withered),
            ),
            (Some(140), &[][..], of_kind(HeartKind::Frozen)),
            (Some(139), &[][..], HudEffects::default()),
            (
                None,
                &[(Poison, Ticks(0))][..],
                of_kind(HeartKind::Poisoned),
            ),
            (
                None,
                &[(Regen, Infinite)][..],
                HudEffects {
                    regeneration: Regeneration::On,
                    ..HudEffects::default()
                },
            ),
            (
                None,
                &[(Hunger, Ticks(0))][..],
                HudEffects {
                    food: FoodKind::Hunger,
                    ..HudEffects::default()
                },
            ),
        ];
        for (frozen, effects, expected) in cases {
            let synced = frozen.map(|ticks_frozen| SyncedData {
                ticks_frozen,
                ..SyncedData::default()
            });
            assert_eq!(
                hud_effects(synced.as_ref(), Some(&effects_with(effects))),
                expected
            );
        }
    }

    #[test]
    fn chh_mov_002_regeneration_wave_lifts_health_hearts_and_stops_when_removed() {
        let heart_ys = |tick, health, max_health, absorption, regeneration| -> Vec<i32> {
            let hearts = Hearts {
                health,
                max_health,
                absorption,
                regeneration,
                ..BASE_HEARTS
            };
            draw_bar(Bar::Hearts(hearts, tick), 480, 270)
                .into_iter()
                .rev()
                .filter_map(|(_, y, region)| (region == "hud/heart/container").then_some(y))
                .collect()
        };
        for (max_health, absorption, tick, lifted) in [
            (20.0, 4, 0, Some(0)),
            (20.0, 4, 9, Some(9)),
            (20.0, 4, 10, None),
            (20.0, 4, 24, None),
            (20.0, 4, 25, Some(0)),
            (20.5, 0, 10, Some(10)),
            (20.5, 0, 25, None),
            (20.5, 0, 26, Some(0)),
        ] {
            let mut expected = heart_ys(tick, 20, max_health, absorption, Regeneration::Off);
            if let Some(index) = lifted {
                expected[index] -= 2;
            }
            assert_eq!(
                heart_ys(tick, 20, max_health, absorption, Regeneration::On),
                expected,
                "max_health={max_health} tick={tick}"
            );
        }
        let shaken = (0..10)
            .find(|&tick| shake(tick, tick as i32) == 1)
            .expect("shake tick in 0..10");
        assert_eq!(
            heart_ys(shaken, 2, 20.0, 0, Regeneration::On)[shaken as usize],
            230
        );

        let (mut app, player) = hud_app((), InitialHealth::new(20.0), FULL_FOOD);
        app.world_mut().entity_mut(player).insert(effects_with(&[(
            MobEffect::Regeneration,
            EffectDuration::Infinite,
        )]));
        app.world_mut().run_schedule(PostUpdate);
        assert!(ys_of(&mut app, "hud/heart/container").contains(&229));
        assert_eq!(
            [1, 9, 10, 11, 24, 25].map(|tick| redraws_at(&mut app, tick)),
            [true, true, true, false, false, true],
            "the pause of the wave draws nothing"
        );

        app.world_mut().entity_mut(player).remove::<ActiveEffects>();
        app.world_mut().run_schedule(PostUpdate);
        assert!(
            ys_of(&mut app, "hud/heart/container")
                .iter()
                .all(|&y| y == 231)
        );

        app.world_mut()
            .entity_mut(player)
            .insert(PlayerGameMode(GameMode::Creative))
            .insert(effects_with(&[(
                MobEffect::Regeneration,
                EffectDuration::Infinite,
            )]));
        app.world_mut().run_schedule(PostUpdate);
        assert!(
            !redraws_at(&mut app, 26),
            "hidden bars have no frame to redraw"
        );
    }

    #[test]
    fn chh_food_002_and_src_005_hud_effects_transitions_and_skip_unrelated() {
        use EffectDuration::Ticks;
        const UNRELATED: (MobEffect, EffectDuration) = (MobEffect::NightVision, Ticks(200));
        let (mut app, player) = hud_app((), InitialHealth::new(20.0), FULL_FOOD);
        let mut frame = |effects: Option<&[(MobEffect, EffectDuration)]>| {
            app.world_mut().increment_change_tick();
            let mut player = app.world_mut().entity_mut(player);
            match effects {
                Some(effects) => player.insert(effects_with(effects)),
                None => player.remove::<ActiveEffects>(),
            };
            app.world_mut().run_schedule(PostUpdate);
            let quads = layer_quads::<HealthLayer>(&mut app).len();
            let sprites = |region| ys_of(&mut app, region).len();
            let counts = [
                "hud/heart/full",
                "hud/heart/poisoned_full",
                "hud/food_full",
                "hud/food_empty_hunger",
                "hud/food_full_hunger",
            ]
            .map(sprites);
            (quads, counts, layer_changed(&mut app))
        };
        for _ in 0..5 {
            frame(None);
        }
        for (effect, counts) in [
            (None, [10, 0, 10, 0, 0]),
            (Some((MobEffect::Poison, Ticks(10))), [0, 10, 10, 0, 0]),
            (Some((MobEffect::Hunger, Ticks(0))), [10, 0, 0, 10, 10]),
            (None, [10, 0, 10, 0, 0]),
        ] {
            let drawn = frame(effect.as_ref().map(core::slice::from_ref));
            assert_eq!((drawn.0, drawn.1), (40, counts), "{effect:?}");
            let with_unrelated: Vec<_> = effect.into_iter().chain([UNRELATED]).collect();
            assert_eq!(
                frame(Some(&with_unrelated)),
                drawn,
                "an effect that the HUD does not read draws nothing: {effect:?}"
            );
        }
    }
}
