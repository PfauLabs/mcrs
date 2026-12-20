use bevy::math::IVec2;
use bevy::prelude::*;
use bevy::time::TimeSystems;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_client_player::{FoodLevel, HardcoreMode, HealthHurtCooldown, HurtCooldownSet};
use mcrs_minecraft_client_session::Player;
use mcrs_minecraft_client_world::GuiTick;
use mcrs_minecraft_engine_damage::Health;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_visual::SyncedData;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_gui_atlas::{GUI_TEXTURES, StitchRequest, StitchRequests};
use mcrs_minecraft_resource::ResourceLocation;

use mcrs_minecraft_gui_scene::GuiBand;
use mcrs_minecraft_gui_scene::GuiLayer;
use mcrs_minecraft_gui_scene::GuiPhase;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::QuadSink;
use mcrs_minecraft_gui_scene::layer_stale;
use mcrs_minecraft_gui_scene::sprite;
use mcrs_minecraft_gui_slots::redraws_on;

use crate::hud_visibility::{HudVisibility, hud_hidden};
use mcrs_minecraft_gui_screen::HidesHud;

const ICON: IVec2 = IVec2::splat(9);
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
const DISPLAY_REFRESH_MS: u64 = 1000;
const REGEN_WAVE_OFFSET: f32 = 5.0;
const REGEN_WAVE_LIFT: i32 = 2;

pub struct HealthHudPlugin;

impl Plugin for HealthHudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HealthBlinkState>()
            .init_resource::<RealClockMs>();
        app.world_mut().spawn(HealthLayer);
        app.world_mut()
            .get_resource_or_init::<StitchRequests>()
            .extend(heart_stitch_requests());
        app.configure_sets(
            FixedPostUpdate,
            HurtCooldownSet.run_if(resource_changed::<GuiTick>),
        );
        app.add_systems(
            First,
            record_real_clock
                .after(TimeSystems)
                .run_if(resource_exists_and_changed::<Time<Real>>),
        );
        app.add_systems(
            FixedPostUpdate,
            tick_health_hud
                .before(HurtCooldownSet)
                .run_if(resource_changed::<GuiTick>),
        );
        app.add_systems(
            PostUpdate,
            draw_health_hud
                .run_if(
                    resource_changed::<GuiTick>
                        .and_then(hearts_animating)
                        .or_else(layer_stale::<HealthLayer>())
                        .or_else(redraws_on::<(HidesHud,)>)
                        .or_else(resource_exists_and_changed::<HudVisibility>)
                        .or_else(resource_exists_and_changed::<HealthBlinkState>)
                        .or_else(
                            any_match_filter::<(
                                With<Player>,
                                Or<(
                                    Changed<PlayerGameMode>,
                                    Changed<Health>,
                                    Changed<FoodLevel>,
                                    Changed<AttributeInstances>,
                                    Changed<HardcoreMode>,
                                    Changed<SyncedData>,
                                )>,
                            )>,
                        )
                        .or_else(any_component_removed::<Player>)
                        .or_else(any_component_removed::<PlayerGameMode>)
                        .or_else(any_component_removed::<Health>)
                        .or_else(any_component_removed::<FoodLevel>)
                        .or_else(any_component_removed::<AttributeInstances>)
                        .or_else(any_component_removed::<HardcoreMode>)
                        .or_else(any_component_removed::<SyncedData>),
                )
                .in_set(GuiPhase::Draw),
        );
    }
}

#[derive(Component, Default)]
#[require(GuiLayer = GuiLayer::new(GuiBand::Hud, 0))]
pub struct HealthLayer;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
struct RealClockMs(u64);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
struct HealthBlinkState {
    blink_end: u64,
    display_health: i32,
    last_health: i32,
    refresh_ms: u64,
}

impl HealthBlinkState {
    fn step(&mut self, tick: u64, health: i32, hurt_cooldown: u8, now_ms: u64) {
        if health < self.last_health && hurt_cooldown > 0 {
            self.blink_end = tick.saturating_add(BLINK_DECREASE_TICKS);
            self.refresh_ms = now_ms;
        } else if health > self.last_health && hurt_cooldown > 0 {
            self.blink_end = tick.saturating_add(BLINK_INCREASE_TICKS);
            self.refresh_ms = now_ms;
        }
        if now_ms.saturating_sub(self.refresh_ms) > DISPLAY_REFRESH_MS {
            self.display_health = health;
            self.refresh_ms = now_ms;
        }
        self.last_health = health;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct HealthEffects {
    poison: bool,
    wither: bool,
    frozen: bool,
    regeneration: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeartKind {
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

#[derive(Clone, Copy, Debug, PartialEq)]
struct Hearts {
    health: f32,
    max_health: f32,
    absorption: f32,
    display_health: i32,
    hardcore: HardcoreMode,
    effects: HealthEffects,
    blinking: BlinkForm,
    tick: u64,
}

const fn fill_sprite(
    kind: HeartKind,
    hardcore: HardcoreMode,
    shape: HeartShape,
    form: BlinkForm,
) -> &'static str {
    use BlinkForm::{Blinking, Plain};
    use HardcoreMode::{Off, On};
    use HeartKind::{Frozen, Normal, Poisoned, Withered};
    use HeartShape::{Full, Half};
    match (kind, hardcore, shape, form) {
        (Normal, Off, Full, Plain) => "hud/heart/full",
        (Normal, Off, Half, Plain) => "hud/heart/half",
        (Normal, Off, Full, Blinking) => "hud/heart/full_blinking",
        (Normal, Off, Half, Blinking) => "hud/heart/half_blinking",
        (Normal, On, Full, Plain) => "hud/heart/hardcore_full",
        (Normal, On, Half, Plain) => "hud/heart/hardcore_half",
        (Normal, On, Full, Blinking) => "hud/heart/hardcore_full_blinking",
        (Normal, On, Half, Blinking) => "hud/heart/hardcore_half_blinking",
        (Poisoned, Off, Full, Plain) => "hud/heart/poisoned_full",
        (Poisoned, Off, Half, Plain) => "hud/heart/poisoned_half",
        (Poisoned, Off, Full, Blinking) => "hud/heart/poisoned_full_blinking",
        (Poisoned, Off, Half, Blinking) => "hud/heart/poisoned_half_blinking",
        (Poisoned, On, Full, Plain) => "hud/heart/poisoned_hardcore_full",
        (Poisoned, On, Half, Plain) => "hud/heart/poisoned_hardcore_half",
        (Poisoned, On, Full, Blinking) => "hud/heart/poisoned_hardcore_full_blinking",
        (Poisoned, On, Half, Blinking) => "hud/heart/poisoned_hardcore_half_blinking",
        (Withered, Off, Full, Plain) => "hud/heart/withered_full",
        (Withered, Off, Half, Plain) => "hud/heart/withered_half",
        (Withered, Off, Full, Blinking) => "hud/heart/withered_full_blinking",
        (Withered, Off, Half, Blinking) => "hud/heart/withered_half_blinking",
        (Withered, On, Full, Plain) => "hud/heart/withered_hardcore_full",
        (Withered, On, Half, Plain) => "hud/heart/withered_hardcore_half",
        (Withered, On, Full, Blinking) => "hud/heart/withered_hardcore_full_blinking",
        (Withered, On, Half, Blinking) => "hud/heart/withered_hardcore_half_blinking",
        (Frozen, Off, Full, Plain) => "hud/heart/frozen_full",
        (Frozen, Off, Half, Plain) => "hud/heart/frozen_half",
        (Frozen, Off, Full, Blinking) => "hud/heart/frozen_full_blinking",
        (Frozen, Off, Half, Blinking) => "hud/heart/frozen_half_blinking",
        (Frozen, On, Full, Plain) => "hud/heart/frozen_hardcore_full",
        (Frozen, On, Half, Plain) => "hud/heart/frozen_hardcore_half",
        (Frozen, On, Full, Blinking) => "hud/heart/frozen_hardcore_full_blinking",
        (Frozen, On, Half, Blinking) => "hud/heart/frozen_hardcore_half_blinking",
    }
}

const fn heart_kind(effects: HealthEffects) -> HeartKind {
    if effects.poison {
        HeartKind::Poisoned
    } else if effects.wither {
        HeartKind::Withered
    } else if effects.frozen {
        HeartKind::Frozen
    } else {
        HeartKind::Normal
    }
}

const fn container_sprite(hardcore: HardcoreMode, form: BlinkForm) -> &'static str {
    match (hardcore, form) {
        (HardcoreMode::Off, BlinkForm::Plain) => "hud/heart/container",
        (HardcoreMode::Off, BlinkForm::Blinking) => "hud/heart/container_blinking",
        (HardcoreMode::On, BlinkForm::Plain) => "hud/heart/container_hardcore",
        (HardcoreMode::On, BlinkForm::Blinking) => "hud/heart/container_hardcore_blinking",
    }
}

const fn absorbing_sprite(
    kind: HeartKind,
    hardcore: HardcoreMode,
    shape: HeartShape,
) -> &'static str {
    if matches!(kind, HeartKind::Withered) {
        return fill_sprite(HeartKind::Withered, hardcore, shape, BlinkForm::Plain);
    }
    match (hardcore, shape) {
        (HardcoreMode::Off, HeartShape::Full) => "hud/heart/absorbing_full",
        (HardcoreMode::Off, HeartShape::Half) => "hud/heart/absorbing_half",
        (HardcoreMode::On, HeartShape::Full) => "hud/heart/absorbing_hardcore_full",
        (HardcoreMode::On, HeartShape::Half) => "hud/heart/absorbing_hardcore_half",
    }
}

fn heart_stitch_requests() -> impl Iterator<Item = StitchRequest> {
    const KINDS: [HeartKind; 4] = [
        HeartKind::Normal,
        HeartKind::Poisoned,
        HeartKind::Withered,
        HeartKind::Frozen,
    ];
    const HARDCORE: [HardcoreMode; 2] = [HardcoreMode::Off, HardcoreMode::On];
    const SHAPES: [HeartShape; 2] = [HeartShape::Full, HeartShape::Half];
    const FORMS: [BlinkForm; 2] = [BlinkForm::Plain, BlinkForm::Blinking];
    let fills = KINDS.into_iter().flat_map(|kind| {
        HARDCORE.into_iter().flat_map(move |hardcore| {
            SHAPES.into_iter().flat_map(move |shape| {
                FORMS.into_iter().flat_map(move |form| {
                    [
                        fill_sprite(kind, hardcore, shape, form),
                        absorbing_sprite(kind, hardcore, shape),
                    ]
                })
            })
        })
    });
    let containers = HARDCORE.into_iter().flat_map(|hardcore| {
        FORMS
            .into_iter()
            .map(move |form| container_sprite(hardcore, form))
    });
    fills
        .chain(containers)
        .filter(|path| !GUI_TEXTURES.contains(path))
        .filter_map(|path| ResourceLocation::new("minecraft", path).ok())
        .map(StitchRequest::Sprite)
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

fn record_real_clock(time: Res<Time<Real>>, mut clock: ResMut<RealClockMs>) {
    let ms = u64::try_from(time.elapsed().as_millis()).unwrap_or(u64::MAX);
    clock.set_if_neq(RealClockMs(ms));
}

fn tick_health_hud(
    player: Query<(&Health, Option<&HealthHurtCooldown>), With<Player>>,
    ticks: Res<GuiTick>,
    clock: Res<RealClockMs>,
    mut blink: ResMut<HealthBlinkState>,
) {
    let Ok((health, cooldown)) = player.single() else {
        return;
    };
    let displayed = displayed_health(health.state().health);
    let hurt_cooldown = cooldown.map_or(0, |cooldown| cooldown.ticks);
    let mut next = *blink;
    next.step(ticks.0, displayed, hurt_cooldown, clock.0);
    blink.set_if_neq(next);
}

fn draw_health_hud(
    player: Query<
        (
            &PlayerGameMode,
            &Health,
            &FoodLevel,
            Option<&AttributeInstances>,
            Option<&HardcoreMode>,
            Option<&SyncedData>,
        ),
        With<Player>,
    >,
    hides_hud: Query<(), With<HidesHud>>,
    hud: Option<Res<HudVisibility>>,
    blink: Res<HealthBlinkState>,
    ticks: Res<GuiTick>,
    size: Res<GuiSize>,
    mut layer: Single<&mut GuiLayer, With<HealthLayer>>,
) {
    let mut out = layer.redraw();
    let Ok((mode, health, food, attributes, hardcore, synced)) = player.single() else {
        return;
    };
    if !matches!(mode.0, GameMode::Survival | GameMode::Adventure)
        || !hides_hud.is_empty()
        || hud_hidden(hud.as_deref())
    {
        return;
    }
    let state = health.state();
    let hearts = Hearts {
        health: state.health,
        max_health: attributes
            .and_then(|attributes| attributes.value(Attribute::MaxHealth))
            .unwrap_or(Attribute::MaxHealth.definition().default) as f32,
        absorption: state.absorption,
        display_health: blink.display_health,
        hardcore: hardcore.copied().unwrap_or_default(),
        effects: HealthEffects {
            frozen: synced.is_some_and(SyncedData::is_fully_frozen),
            ..HealthEffects::default()
        },
        blinking: blink_phase(ticks.0, blink.blink_end),
        tick: ticks.0,
    };
    push_hearts(hearts, *size, &mut out);
    push_food_bar(*food, ticks.0, *size, &mut out);
}

fn push_hearts(hearts: Hearts, size: GuiSize, quads: &mut impl QuadSink) {
    let limit = max_health_limit();
    let health = displayed_health(hearts.health);
    let absorption = displayed_absorption(hearts.absorption);
    let display_health = hearts.display_health.max(0);
    let health_limit = hearts
        .max_health
        .clamp(0.0, limit)
        .max(display_health as f32)
        .max(health as f32);
    let health_hearts = (health_limit / 2.0).ceil() as i32;
    let absorption_hearts = (absorption as f32 / 2.0).ceil() as i32;
    let total_hearts = health_hearts.saturating_add(absorption_hearts);
    let rows = ((health_limit + absorption as f32) / HEALTH_PER_ROW).ceil() as i32;
    let row_height = (ROW_HEIGHT_BASE - rows).max(MIN_ROW_HEIGHT);
    let kind = heart_kind(hearts.effects);
    let container = container_sprite(hearts.hardcore, hearts.blinking);
    let is_shaking = shakes(health, absorption);
    let left = (size.width >> 1) - HALF_HOTBAR_WIDTH;
    let bottom = size.height - ROW_ZERO_ABOVE_BOTTOM;
    for index in (0..total_hearts).rev() {
        let shake = if is_shaking {
            shake(hearts.tick, index)
        } else {
            0
        };
        let lift = regeneration_lift(
            index,
            health_hearts,
            health_limit,
            hearts.tick,
            hearts.effects.regeneration,
        );
        let at = IVec2::new(
            left + ICON_STEP * (index % ICONS_PER_ROW),
            bottom - row_height * (index / ICONS_PER_ROW) + shake - lift,
        );
        quads.push(sprite(at, ICON, container));
        if index >= health_hearts {
            let absorbed_points = 2 * (index - health_hearts);
            if absorbed_points < absorption {
                let shape = shape_for(absorbed_points, absorption);
                quads.push(sprite(
                    at,
                    ICON,
                    absorbing_sprite(kind, hearts.hardcore, shape),
                ));
            }
        }
        let points = 2 * index;
        if hearts.blinking == BlinkForm::Blinking && points < display_health {
            let shape = shape_for(points, display_health);
            quads.push(sprite(
                at,
                ICON,
                fill_sprite(kind, hearts.hardcore, shape, BlinkForm::Blinking),
            ));
        }
        if points < health {
            let shape = shape_for(points, health);
            quads.push(sprite(
                at,
                ICON,
                fill_sprite(kind, hearts.hardcore, shape, BlinkForm::Plain),
            ));
        }
    }
}

fn push_food_bar(food: FoodLevel, tick: u64, size: GuiSize, quads: &mut impl QuadSink) {
    let right = (size.width >> 1) + HALF_HOTBAR_WIDTH - ICON.x;
    let top = size.height - ROW_ZERO_ABOVE_BOTTOM;
    let shaking = food_shakes(food, tick);
    for index in 0..ICONS_PER_ROW {
        let offset = if shaking { food_shake(tick, index) } else { 0 };
        let at = IVec2::new(right - ICON_STEP * index, top + offset);
        quads.push(sprite(at, ICON, "hud/food_empty"));
        let points = 2 * index + 1;
        if points < food.food {
            quads.push(sprite(at, ICON, "hud/food_full"));
        } else if points == food.food {
            quads.push(sprite(at, ICON, "hud/food_half"));
        }
    }
}

fn max_health_limit() -> f32 {
    Attribute::MaxHealth.definition().range.max as f32
}

fn max_absorption_limit() -> f32 {
    Attribute::MaxAbsorption.definition().range.max as f32
}

fn displayed_health(health: f32) -> i32 {
    health.ceil().clamp(0.0, max_health_limit()) as i32
}

fn displayed_absorption(absorption: f32) -> i32 {
    absorption.ceil().clamp(0.0, max_absorption_limit()) as i32
}

fn shakes(health: i32, absorption: i32) -> bool {
    health.saturating_add(absorption) <= SHAKE_HEALTH
}

fn food_shakes(food: FoodLevel, tick: u64) -> bool {
    let period = (3 * u64::from(food.food.max(0).cast_unsigned())).saturating_add(1);
    food.saturation <= 0.0 && tick.is_multiple_of(period)
}

fn regeneration_lift(
    index: i32,
    health_hearts: i32,
    health_limit: f32,
    tick: u64,
    active: bool,
) -> i32 {
    if !active {
        return 0;
    }
    let period = ((health_limit + REGEN_WAVE_OFFSET).ceil() as u64).max(1);
    let raised = tick % period;
    if raised < u64::from(health_hearts.max(0).cast_unsigned())
        && u64::from(index.max(0).cast_unsigned()) == raised
    {
        REGEN_WAVE_LIFT
    } else {
        0
    }
}

fn hearts_animating(
    players: Query<(&Health, &FoodLevel), With<Player>>,
    blink: Res<HealthBlinkState>,
    ticks: Res<GuiTick>,
    mut last_phase: Local<BlinkForm>,
    mut last_food_shaking: Local<bool>,
) -> bool {
    let phase = blink_phase(ticks.0, blink.blink_end);
    let blink_flipped = phase != *last_phase;
    if blink_flipped {
        *last_phase = phase;
    }
    let mut players_shaking = false;
    let mut food_shaking = false;
    for (health, food) in &players {
        let state = health.state();
        players_shaking |= shakes(
            displayed_health(state.health),
            displayed_absorption(state.absorption),
        );
        food_shaking |= food_shakes(*food, ticks.0);
    }
    let was_food_shaking = std::mem::replace(&mut *last_food_shaking, food_shaking);
    blink_flipped || food_shaking || was_food_shaking || players_shaking
}

fn hash_icon(tick: u64, index: i32) -> u32 {
    let mut mixed =
        (tick as u32).wrapping_mul(0x9E37_79B9) ^ index.cast_unsigned().wrapping_mul(0x85EB_CA6B);
    mixed ^= mixed >> 16;
    mixed = mixed.wrapping_mul(0x7FEB_352D);
    mixed ^= mixed >> 15;
    mixed
}

fn shake(tick: u64, heart: i32) -> i32 {
    i32::from(hash_icon(tick, heart) & 1 == 1)
}

fn food_shake(tick: u64, icon: i32) -> i32 {
    (hash_icon(tick, icon) % 3) as i32 - 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_engine_damage::{
        HealthRequest, HealthRequestPlugin, InitialHealth, spawn_health_now,
    };
    use mcrs_minecraft_gui_scene::GuiQuad;

    #[derive(Clone, Copy)]
    enum Bar {
        Hearts(Hearts),
        Food(FoodLevel, u64),
    }

    struct Case {
        bar: Bar,
        width: i32,
        height: i32,
        count: usize,
        first: &'static [(i32, i32, &'static str)],
    }

    const NO_EFFECTS: HealthEffects = HealthEffects {
        poison: false,
        wither: false,
        frozen: false,
        regeneration: false,
    };

    const fn hearts(health: f32, max_health: f32, hardcore: HardcoreMode) -> Bar {
        Bar::Hearts(Hearts {
            health,
            max_health,
            absorption: 0.0,
            display_health: 0,
            hardcore,
            effects: NO_EFFECTS,
            blinking: BlinkForm::Plain,
            tick: 0,
        })
    }

    const fn steady_food(food: i32) -> Bar {
        Bar::Food(
            FoodLevel {
                food,
                saturation: 5.0,
            },
            0,
        )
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
            Bar::Hearts(hearts) => push_hearts(hearts, size, &mut quads),
            Bar::Food(food, tick) => push_food_bar(food, tick, size, &mut quads),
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
        health: 0.0,
        max_health: 20.0,
        absorption: 0.0,
        display_health: 0,
        hardcore: HardcoreMode::Off,
        effects: NO_EFFECTS,
        blinking: BlinkForm::Plain,
        tick: 0,
    };

    const CASES: [Case; 7] = [
        Case {
            bar: hearts(6.5, 8.0, HardcoreMode::Off),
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
            bar: hearts(5.0, 7.0, HardcoreMode::On),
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
            bar: hearts(22.0, 22.0, HardcoreMode::Off),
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
            bar: hearts(21.5, 2.0, HardcoreMode::Off),
            width: 480,
            height: 270,
            count: 22,
            first: &[
                (149, 221, "hud/heart/container"),
                (149, 221, "hud/heart/full"),
            ],
        },
        Case {
            bar: hearts(200.0, 200.0, HardcoreMode::Off),
            width: 480,
            height: 270,
            count: 200,
            first: &[
                (221, 204, "hud/heart/container"),
                (221, 204, "hud/heart/full"),
            ],
        },
        Case {
            bar: steady_food(7),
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
            bar: steady_food(0),
            width: 481,
            height: 270,
            count: 10,
            first: &[(322, 231, "hud/food_empty"), (314, 231, "hud/food_empty")],
        },
    ];

    #[test]
    fn hearts_and_food_follow_the_layout() {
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
    fn chh_cnt_001_002_and_chh_src_003_absorption_and_row_compression() {
        let cases = [
            (20.0, 4.0, 157, 221, 12, "hud/heart/absorbing_full"),
            (19.0, 1.0, 149, 220, 11, "hud/heart/absorbing_half"),
            (20.0, 20.0, 221, 221, 20, "hud/heart/absorbing_full"),
            (160.0, 20.0, 221, 207, 90, "hud/heart/absorbing_full"),
        ];
        for (max_health, absorption, expected_x, expected_y, expected_hearts, top_sprite) in cases {
            let drawn = draw_bar(
                Bar::Hearts(Hearts {
                    health: max_health,
                    max_health,
                    absorption,
                    ..BASE_HEARTS
                }),
                480,
                270,
            );
            assert_eq!(drawn.len(), expected_hearts as usize * 2);
            assert_eq!(drawn[0], (expected_x, expected_y, "hud/heart/container"));
            assert_eq!(drawn[1], (expected_x, expected_y, top_sprite));
        }
    }

    #[test]
    fn chh_spr_001_002_priority_hardcore_and_absorption_fill_variants() {
        let priority = [
            (true, true, true, HeartKind::Poisoned),
            (false, true, true, HeartKind::Withered),
            (false, false, true, HeartKind::Frozen),
            (false, false, false, HeartKind::Normal),
        ];
        for (poison, wither, frozen, expected) in priority {
            assert_eq!(
                heart_kind(HealthEffects {
                    poison,
                    wither,
                    frozen,
                    regeneration: false,
                }),
                expected
            );
        }
        let cases = [
            (
                HealthEffects {
                    poison: true,
                    ..NO_EFFECTS
                },
                HardcoreMode::Off,
                BlinkForm::Plain,
                &[
                    "hud/heart/container",
                    "hud/heart/absorbing_full",
                    "hud/heart/container",
                    "hud/heart/poisoned_half",
                ][..],
            ),
            (
                HealthEffects {
                    frozen: true,
                    ..NO_EFFECTS
                },
                HardcoreMode::On,
                BlinkForm::Blinking,
                &[
                    "hud/heart/container_hardcore_blinking",
                    "hud/heart/absorbing_hardcore_full",
                    "hud/heart/container_hardcore_blinking",
                    "hud/heart/frozen_hardcore_full_blinking",
                    "hud/heart/frozen_hardcore_half",
                ][..],
            ),
            (
                HealthEffects {
                    wither: true,
                    ..NO_EFFECTS
                },
                HardcoreMode::On,
                BlinkForm::Blinking,
                &[
                    "hud/heart/container_hardcore_blinking",
                    "hud/heart/withered_hardcore_full",
                    "hud/heart/container_hardcore_blinking",
                    "hud/heart/withered_hardcore_full_blinking",
                    "hud/heart/withered_hardcore_half",
                ][..],
            ),
        ];
        for (effects, hardcore, blinking, expected) in cases {
            let drawn = draw_bar(
                Bar::Hearts(Hearts {
                    health: 1.0,
                    max_health: 2.0,
                    absorption: 2.0,
                    display_health: 2,
                    hardcore,
                    effects,
                    blinking,
                    tick: 0,
                }),
                480,
                270,
            );
            let names: Vec<_> = drawn.iter().map(|q| q.2).collect();
            assert_eq!(names, expected);
        }
    }

    #[test]
    fn chh_blk_002_003_and_chh_draw_001_002_blink_phases_and_layers() {
        let mut state = HealthBlinkState::default();
        for (tick, hp, k, ms, want) in [
            (1, 20, 0, 1001, (20, 0, 20)),
            (2, 13, 20, 1200, (20, 22, 13)),
            (3, 13, 19, 2200, (20, 22, 13)),
            (4, 13, 18, 2201, (13, 22, 13)),
            (10, 16, 10, 2300, (13, 20, 16)),
        ] {
            state.step(tick, hp, k, ms);
            assert_eq!(
                (state.display_health, state.blink_end, state.last_health),
                want
            );
        }
        let flashes = |len: u64| -> Vec<u64> {
            (1..=len)
                .filter(|q| blink_phase(len - q, len) == BlinkForm::Blinking)
                .collect()
        };
        assert_eq!(flashes(20), vec![3, 4, 5, 9, 10, 11, 15, 16, 17]);
        assert_eq!(flashes(10), vec![3, 4, 5, 9, 10]);
        let drawn = draw_bar(
            Bar::Hearts(Hearts {
                health: 13.0,
                display_health: 20,
                blinking: BlinkForm::Blinking,
                tick: 5,
                ..BASE_HEARTS
            }),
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
    fn chh_mov_001_002_shake_threshold_and_regeneration_wave() {
        assert!(
            [shakes(4, 0), shakes(2, 2), !shakes(2, 3)]
                .into_iter()
                .all(core::convert::identity)
        );
        for tick in 0..25u64 {
            let lifted: Vec<i32> = (0..11)
                .filter(|&i| regeneration_lift(i, 10, 20.0, tick, true) == REGEN_WAVE_LIFT)
                .collect();
            let expected: Vec<i32> = if tick < 10 { vec![tick as i32] } else { vec![] };
            assert_eq!(lifted, expected);
        }
        let drawn = draw_bar(
            Bar::Hearts(Hearts {
                health: 2.0,
                absorption: 2.0,
                effects: HealthEffects {
                    regeneration: true,
                    ..NO_EFFECTS
                },
                ..BASE_HEARTS
            }),
            480,
            270,
        );
        let heart0_y = drawn
            .iter()
            .rfind(|q| q.0 == 149 && q.2 == "hud/heart/container")
            .unwrap()
            .1;
        let heart1_y = drawn
            .iter()
            .rfind(|q| q.0 == 157 && q.2 == "hud/heart/container")
            .unwrap()
            .1;
        assert!((229..=230).contains(&heart0_y));
        assert!((231..=232).contains(&heart1_y));
        assert!((221..=222).contains(&drawn[0].1));
    }

    #[test]
    fn chh_food_003_food_bar_shakes_when_saturation_is_empty() {
        let full_sat = FoodLevel {
            food: 0,
            saturation: 1.0,
        };
        let empty = FoodLevel {
            food: 0,
            saturation: 0.0,
        };
        let full = FoodLevel {
            food: 20,
            saturation: 0.0,
        };
        assert!(!food_shakes(full_sat, 0));
        assert!((0..4).all(|tick| food_shakes(empty, tick)));
        assert_eq!(
            [0, 1, 60, 61].map(|tick| food_shakes(full, tick)),
            [true, false, false, true]
        );
        let steady = draw_bar(Bar::Food(full, 1), 480, 270);
        assert!(steady.iter().all(|q| q.1 == 231));
        let shaking = draw_bar(Bar::Food(empty, 0), 480, 270);
        assert!(shaking.iter().all(|q| (230..=232).contains(&q.1)));
        assert!(shaking.iter().any(|q| q.1 != 231));

        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .insert_resource(GuiSize {
                width: 480,
                height: 270,
                scale: 1,
                framebuffer: UVec2::new(480, 270),
            })
            .insert_resource(GuiTick(61))
            .add_plugins(HealthHudPlugin);
        let player = app
            .world_mut()
            .spawn((Player, PlayerGameMode(GameMode::Survival), full))
            .id();
        spawn_health_now(
            &mut app.world_mut().entity_mut(player),
            InitialHealth::new(20.0),
        );
        let food_ys = |app: &mut App| -> Vec<i32> {
            app.world_mut()
                .query_filtered::<&GuiLayer, With<HealthLayer>>()
                .single(app.world())
                .unwrap()
                .quads()
                .iter()
                .filter_map(|q| match q {
                    GuiQuad::Sprite { rect, region, .. } if *region == "hud/food_empty" => {
                        Some(rect.min.y)
                    }
                    _ => None,
                })
                .collect()
        };
        app.world_mut().run_schedule(PostUpdate);
        assert!(food_ys(&mut app).iter().any(|&y| y != 231));
        app.world_mut().resource_mut::<GuiTick>().0 = 63;
        app.world_mut().run_schedule(PostUpdate);
        assert!(food_ys(&mut app).iter().all(|&y| y == 231));

        let mut gate_app = App::new();
        gate_app
            .add_plugins(HealthRequestPlugin)
            .insert_resource(HealthBlinkState::default())
            .insert_resource(GuiTick(61));
        let gate_player = gate_app.world_mut().spawn((Player, full)).id();
        spawn_health_now(
            &mut gate_app.world_mut().entity_mut(gate_player),
            InitialHealth::new(20.0),
        );
        assert!(
            gate_app
                .world_mut()
                .run_system_cached(hearts_animating)
                .unwrap()
        );
        gate_app.world_mut().resource_mut::<GuiTick>().0 = 63;
        assert!(
            gate_app
                .world_mut()
                .run_system_cached(hearts_animating)
                .unwrap()
        );
        gate_app.world_mut().resource_mut::<GuiTick>().0 = 64;
        assert!(
            !gate_app
                .world_mut()
                .run_system_cached(hearts_animating)
                .unwrap()
        );
    }

    #[test]
    fn chh_blk_and_mov_app_gates_cooldown_handles_stalls_and_shake() {
        use mcrs_minecraft_client_player::ClientPlayerPlugin;
        use mcrs_minecraft_client_world::GuiTickPlugin;

        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .insert_resource(GuiSize {
                width: 480,
                height: 270,
                scale: 1,
                framebuffer: UVec2::new(480, 270),
            })
            .add_plugins((ClientPlayerPlugin, GuiTickPlugin, HealthHudPlugin));
        let player = app
            .world_mut()
            .spawn((
                Player,
                PlayerGameMode(GameMode::Survival),
                FoodLevel {
                    food: 20,
                    saturation: 5.0,
                },
            ))
            .id();
        spawn_health_now(
            &mut app.world_mut().entity_mut(player),
            InitialHealth::new(20.0),
        );
        let quads = |app: &mut App| {
            app.world_mut()
                .query_filtered::<&GuiLayer, With<HealthLayer>>()
                .single(app.world())
                .unwrap()
                .quads()
                .to_vec()
        };
        let has_blink = |app: &mut App| {
            quads(app).iter().any(|q| {
                matches!(q, GuiQuad::Sprite { region, .. } if *region == "hud/heart/container_blinking")
            })
        };
        let ys = |app: &mut App| -> Vec<i32> {
            quads(app)
                .iter()
                .filter_map(|q| match q {
                    GuiQuad::Sprite { rect, region, .. } if *region == "hud/heart/container" => {
                        Some(rect.min.y)
                    }
                    _ => None,
                })
                .collect()
        };
        app.world_mut().resource_mut::<RealClockMs>().0 = 1001;
        app.world_mut().run_schedule(FixedUpdate);
        app.world_mut().run_schedule(FixedPostUpdate);
        app.world_mut().run_schedule(PostUpdate);
        assert!(!has_blink(&mut app));
        app.world_mut()
            .write_message(HealthRequest::set(player, 13.0));
        app.world_mut().run_schedule(Update);
        app.world_mut()
            .get_mut::<HealthHurtCooldown>(player)
            .unwrap()
            .ticks = 20;
        app.world_mut().run_schedule(FixedPostUpdate);
        assert_eq!(
            app.world().get::<HealthHurtCooldown>(player).unwrap().ticks,
            20
        );
        app.world_mut().run_schedule(FixedUpdate);
        app.world_mut().run_schedule(FixedPostUpdate);
        app.world_mut().run_schedule(PostUpdate);
        assert_eq!(
            app.world().get::<HealthHurtCooldown>(player).unwrap().ticks,
            19
        );
        let blink_end = app.world().resource::<HealthBlinkState>().blink_end;
        assert_eq!(blink_end, 22);
        assert!(!has_blink(&mut app));
        app.world_mut().resource_mut::<GuiTick>().0 = blink_end - 15;
        app.world_mut().run_schedule(PostUpdate);
        assert!(has_blink(&mut app));
        app.world_mut().resource_mut::<GuiTick>().0 = blink_end - 14;
        app.world_mut().run_schedule(PostUpdate);
        assert!(!has_blink(&mut app));
        app.world_mut()
            .write_message(HealthRequest::set(player, 2.0));
        app.world_mut()
            .write_message(HealthRequest::set_absorption(player, 2.0));
        app.world_mut().run_schedule(Update);
        app.world_mut().resource_mut::<GuiTick>().0 += 1;
        app.world_mut().run_schedule(PostUpdate);
        assert!(ys(&mut app).iter().any(|&y| y == 232 || y == 222));
        app.world_mut()
            .write_message(HealthRequest::set_absorption(player, 3.0));
        app.world_mut().run_schedule(Update);
        app.world_mut().resource_mut::<GuiTick>().0 += 1;
        app.world_mut().run_schedule(PostUpdate);
        assert!(ys(&mut app).iter().all(|&y| y == 231 || y == 221));
    }

    #[test]
    fn chh_mov_001_hearts_animating_gates_on_shake_threshold() {
        let mut app = App::new();
        app.add_plugins(HealthRequestPlugin)
            .insert_resource(HealthBlinkState::default())
            .insert_resource(GuiTick(0));
        let player = app
            .world_mut()
            .spawn((
                Player,
                FoodLevel {
                    food: 20,
                    saturation: 5.0,
                },
            ))
            .id();
        spawn_health_now(
            &mut app.world_mut().entity_mut(player),
            InitialHealth::new(2.0),
        );
        app.world_mut()
            .write_message(HealthRequest::set_absorption(player, 2.0));
        app.world_mut().run_schedule(Update);
        assert!(app.world_mut().run_system_cached(hearts_animating).unwrap());
        app.world_mut().resource_mut::<GuiTick>().0 = 1;
        assert!(app.world_mut().run_system_cached(hearts_animating).unwrap());
        app.world_mut()
            .write_message(HealthRequest::set_absorption(player, 3.0));
        app.world_mut().run_schedule(Update);
        assert!(!app.world_mut().run_system_cached(hearts_animating).unwrap());
    }
}
