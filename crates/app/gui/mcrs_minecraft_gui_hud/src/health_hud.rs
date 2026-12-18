use bevy::math::IVec2;
use bevy::prelude::*;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_client_player::{FoodLevel, HardcoreMode};
use mcrs_minecraft_client_session::Player;
use mcrs_minecraft_client_world::GuiTick;
use mcrs_minecraft_damage::Vitals;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_gui_atlas::{StitchRequest, StitchRequests};
use mcrs_minecraft_gui_scene::GuiBand;
use mcrs_minecraft_gui_scene::GuiLayer;
use mcrs_minecraft_gui_scene::GuiPhase;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::QuadSink;
use mcrs_minecraft_gui_scene::layer_stale;
use mcrs_minecraft_gui_scene::sprite;
use mcrs_minecraft_gui_slots::redraws_on;
use mcrs_minecraft_resource::ResourceLocation;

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
const HURT_BLINK_TICKS: u64 = 20;
const HEAL_BLINK_TICKS: u64 = 10;
const DISPLAY_HEALTH_HOLD_TICKS: u64 = 20;
const BLINKING_HEART_SPRITES: [&str; 6] = [
    "minecraft:hud/heart/container_blinking",
    "minecraft:hud/heart/full_blinking",
    "minecraft:hud/heart/half_blinking",
    "minecraft:hud/heart/container_hardcore_blinking",
    "minecraft:hud/heart/hardcore_full_blinking",
    "minecraft:hud/heart/hardcore_half_blinking",
];

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
struct HealthBlinkState {
    last_health: Option<i32>,
    display_health: i32,
    blink_until_tick: u64,
    last_change_tick: u64,
}

impl HealthBlinkState {
    fn observe(&mut self, health: i32, tick: u64) -> (i32, bool) {
        match self.last_health {
            None => {
                self.last_health = Some(health);
                self.display_health = health;
                self.last_change_tick = tick;
            }
            Some(prev) => {
                if health < prev {
                    self.last_change_tick = tick;
                    self.blink_until_tick = tick.saturating_add(HURT_BLINK_TICKS);
                } else if health > prev {
                    self.last_change_tick = tick;
                    self.blink_until_tick = tick.saturating_add(HEAL_BLINK_TICKS);
                }
                if tick.saturating_sub(self.last_change_tick) >= DISPLAY_HEALTH_HOLD_TICKS {
                    self.display_health = health;
                }
                self.last_health = Some(health);
            }
        }
        let blinking = self.blink_until_tick > tick
            && ((self.blink_until_tick - tick) / 3)
                .is_multiple_of(2)
                .eq(&false);
        (self.display_health, blinking)
    }

    fn is_animating(&self, tick: u64) -> bool {
        self.blink_until_tick >= tick
            || self
                .last_health
                .is_some_and(|health| self.display_health != health)
    }
}

pub struct HealthHudPlugin;

impl Plugin for HealthHudPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut()
            .get_resource_or_init::<StitchRequests>()
            .extend(
                BLINKING_HEART_SPRITES
                    .into_iter()
                    .filter_map(|path| ResourceLocation::new_static(path).ok())
                    .map(StitchRequest::Sprite),
            );
        app.init_resource::<HealthBlinkState>();
        app.world_mut().spawn(HealthLayer);
        app.add_systems(
            PostUpdate,
            draw_health_hud
                .run_if(
                    layer_stale::<HealthLayer>()
                        .or_else(redraws_on::<(HidesHud,)>)
                        .or_else(resource_exists_and_changed::<HudVisibility>)
                        .or_else(resource_changed::<GuiTick>.and_then(hud_animating))
                        .or_else(
                            any_match_filter::<(
                                With<Player>,
                                Or<(
                                    Changed<PlayerGameMode>,
                                    Changed<Vitals>,
                                    Changed<FoodLevel>,
                                    Changed<AttributeInstances>,
                                    Changed<HardcoreMode>,
                                )>,
                            )>,
                        )
                        .or_else(any_component_removed::<Player>)
                        .or_else(any_component_removed::<PlayerGameMode>)
                        .or_else(any_component_removed::<Vitals>)
                        .or_else(any_component_removed::<FoodLevel>)
                        .or_else(any_component_removed::<AttributeInstances>)
                        .or_else(any_component_removed::<HardcoreMode>),
                )
                .in_set(GuiPhase::Draw),
        );
    }
}

#[derive(Component, Default)]
#[require(GuiLayer = GuiLayer::new(GuiBand::Hud, 0))]
pub struct HealthLayer;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Hearts {
    health: f32,
    display_health: i32,
    blinking: bool,
    max_health: f32,
    hardcore: HardcoreMode,
    tick: u64,
}

struct HeartSprites {
    container: &'static str,
    container_blinking: &'static str,
    full: &'static str,
    full_blinking: &'static str,
    half: &'static str,
    half_blinking: &'static str,
}

const NORMAL_HEARTS: HeartSprites = HeartSprites {
    container: "hud/heart/container",
    container_blinking: "hud/heart/container_blinking",
    full: "hud/heart/full",
    full_blinking: "hud/heart/full_blinking",
    half: "hud/heart/half",
    half_blinking: "hud/heart/half_blinking",
};

const HARDCORE_HEARTS: HeartSprites = HeartSprites {
    container: "hud/heart/container_hardcore",
    container_blinking: "hud/heart/container_hardcore_blinking",
    full: "hud/heart/hardcore_full",
    full_blinking: "hud/heart/hardcore_full_blinking",
    half: "hud/heart/hardcore_half",
    half_blinking: "hud/heart/hardcore_half_blinking",
};

fn draw_health_hud(
    player: Query<
        (
            &PlayerGameMode,
            &Vitals,
            &FoodLevel,
            Option<&AttributeInstances>,
            Option<&HardcoreMode>,
        ),
        With<Player>,
    >,
    hides_hud: Query<(), With<HidesHud>>,
    hud: Option<Res<HudVisibility>>,
    ticks: Res<GuiTick>,
    size: Res<GuiSize>,
    mut blink_state: ResMut<HealthBlinkState>,
    mut layer: Single<&mut GuiLayer, With<HealthLayer>>,
) {
    let mut out = layer.redraw();
    let Ok((mode, vitals, food, attributes, hardcore)) = player.single() else {
        *blink_state = HealthBlinkState::default();
        return;
    };
    if !matches!(mode.0, GameMode::Survival | GameMode::Adventure)
        || !hides_hud.is_empty()
        || hud_hidden(hud.as_deref())
    {
        return;
    }
    let current_health = displayed_health(vitals.health);
    let (display_health, blinking) = blink_state.observe(current_health, ticks.0);
    let hearts = Hearts {
        health: vitals.health,
        display_health,
        blinking,
        max_health: attributes
            .and_then(|attributes| attributes.value(Attribute::MaxHealth))
            .unwrap_or(Attribute::MaxHealth.definition().default) as f32,
        hardcore: hardcore.copied().unwrap_or_default(),
        tick: ticks.0,
    };
    push_hearts(hearts, *size, &mut out);
    push_food_bar(food.food, food.saturation, ticks.0, *size, &mut out);
}

fn push_hearts(hearts: Hearts, size: GuiSize, quads: &mut impl QuadSink) {
    let limit = max_health_limit();
    let health = displayed_health(hearts.health);
    let health_limit = hearts
        .max_health
        .clamp(0.0, limit)
        .max(health.max(hearts.display_health) as f32);
    let count = (health_limit / 2.0).ceil() as i32;
    let rows = (health_limit / HEALTH_PER_ROW).ceil() as i32;
    let row_height = (ROW_HEIGHT_BASE - rows).max(MIN_ROW_HEIGHT);
    let sprites = match hearts.hardcore {
        HardcoreMode::Off => &NORMAL_HEARTS,
        HardcoreMode::On => &HARDCORE_HEARTS,
    };
    let left = (size.width >> 1) - HALF_HOTBAR_WIDTH;
    let bottom = size.height - ROW_ZERO_ABOVE_BOTTOM;
    for index in (0..count).rev() {
        let shake = if shakes(health) {
            shake(hearts.tick, index)
        } else {
            0
        };
        let at = IVec2::new(
            left + ICON_STEP * (index % ICONS_PER_ROW),
            bottom - row_height * (index / ICONS_PER_ROW) + shake,
        );
        let container = if hearts.blinking {
            sprites.container_blinking
        } else {
            sprites.container
        };
        quads.push(sprite(at, ICON, container));
        let points = 2 * index;
        if hearts.blinking && points < hearts.display_health {
            let trail = if points + 1 == hearts.display_health {
                sprites.half_blinking
            } else {
                sprites.full_blinking
            };
            quads.push(sprite(at, ICON, trail));
        }
        if points < health {
            let fill = if points + 1 == health {
                sprites.half
            } else {
                sprites.full
            };
            quads.push(sprite(at, ICON, fill));
        }
    }
}

fn push_food_bar(food: i32, saturation: f32, tick: u64, size: GuiSize, quads: &mut impl QuadSink) {
    let right = (size.width >> 1) + HALF_HOTBAR_WIDTH - ICON.x;
    let top = size.height - ROW_ZERO_ABOVE_BOTTOM;
    let period = u64::from(food.max(0) as u32 * 3 + 1);
    let bobbing = saturation <= 0.0 && tick.is_multiple_of(period);
    for index in 0..ICONS_PER_ROW {
        let bob = if bobbing { food_bob(tick, index) } else { 0 };
        let at = IVec2::new(right - ICON_STEP * index, top + bob);
        quads.push(sprite(at, ICON, "hud/food_empty"));
        let points = 2 * index + 1;
        if points < food {
            quads.push(sprite(at, ICON, "hud/food_full"));
        } else if points == food {
            quads.push(sprite(at, ICON, "hud/food_half"));
        }
    }
}

fn max_health_limit() -> f32 {
    Attribute::MaxHealth.definition().range.max as f32
}

fn displayed_health(health: f32) -> i32 {
    health.ceil().clamp(0.0, max_health_limit()) as i32
}

fn shakes(displayed_health: i32) -> bool {
    displayed_health <= SHAKE_HEALTH
}

fn hud_animating(
    players: Query<(&Vitals, &FoodLevel), With<Player>>,
    ticks: Res<GuiTick>,
    blink_state: Res<HealthBlinkState>,
) -> bool {
    blink_state.is_animating(ticks.0)
        || players
            .iter()
            .any(|(vitals, food)| shakes(displayed_health(vitals.health)) || food.saturation <= 0.0)
}

fn food_bob(tick: u64, slot: i32) -> i32 {
    let mut mixed =
        (tick as u32).wrapping_mul(0x85EB_CA6B) ^ slot.cast_unsigned().wrapping_mul(0x9E37_79B9);
    mixed ^= mixed >> 16;
    mixed = mixed.wrapping_mul(0x7FEB_352D);
    mixed ^= mixed >> 15;
    (mixed % 3) as i32 - 1
}

fn shake(tick: u64, heart: i32) -> i32 {
    let mut mixed =
        (tick as u32).wrapping_mul(0x9E37_79B9) ^ heart.cast_unsigned().wrapping_mul(0x85EB_CA6B);
    mixed ^= mixed >> 16;
    mixed = mixed.wrapping_mul(0x7FEB_352D);
    mixed ^= mixed >> 15;
    i32::from(mixed & 1 == 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_gui_scene::GuiQuad;

    enum Bar {
        Hearts(Hearts),
        Food(i32),
    }

    struct Case {
        bar: Bar,
        width: i32,
        height: i32,
        count: usize,
        first: &'static [(i32, i32, &'static str)],
    }

    const fn hearts(health: f32, max_health: f32, hardcore: HardcoreMode) -> Bar {
        Bar::Hearts(Hearts {
            health,
            display_health: 0,
            blinking: false,
            max_health,
            hardcore,
            tick: 0,
        })
    }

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
            bar: Bar::Food(7),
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
            bar: Bar::Food(0),
            width: 481,
            height: 270,
            count: 10,
            first: &[(322, 231, "hud/food_empty"), (314, 231, "hud/food_empty")],
        },
    ];

    #[test]
    fn hearts_and_food_follow_the_layout() {
        for (number, case) in CASES.iter().enumerate() {
            let size = GuiSize {
                width: case.width,
                height: case.height,
                scale: 1,
                framebuffer: UVec2::new(case.width.unsigned_abs(), case.height.unsigned_abs()),
            };
            let mut quads = Vec::new();
            match case.bar {
                Bar::Hearts(hearts) => push_hearts(hearts, size, &mut quads),
                Bar::Food(food) => push_food_bar(food, 5.0, 0, size, &mut quads),
            }
            let drawn: Vec<(i32, i32, &str)> = quads
                .iter()
                .filter_map(|quad| match *quad {
                    GuiQuad::Sprite { rect, region, .. } if rect.size() == ICON => {
                        Some((rect.min.x, rect.min.y, region))
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(drawn.len(), case.count, "case {number}");
            assert_eq!(
                drawn.get(..case.first.len()),
                Some(case.first),
                "case {number}"
            );
        }
    }

    #[test]
    fn damage_triggers_blinking_containers_and_trailing_health_sprites() {
        let mut blink = HealthBlinkState::default();
        assert_eq!(blink.observe(20, 100), (20, false));
        let (display, _) = blink.observe(18, 101);
        assert_eq!(display, 20);
        let (display_at_104, blinking_at_104) = blink.observe(18, 104);
        assert_eq!(display_at_104, 20);
        assert!(blinking_at_104);

        let size = GuiSize {
            width: 480,
            height: 270,
            scale: 1,
            framebuffer: UVec2::new(480, 270),
        };
        let mut quads = Vec::new();
        push_hearts(
            Hearts {
                health: 18.0,
                display_health: display_at_104,
                blinking: blinking_at_104,
                max_health: 20.0,
                hardcore: HardcoreMode::Off,
                tick: 104,
            },
            size,
            &mut quads,
        );
        let names: Vec<&str> = quads
            .iter()
            .filter_map(|quad| match *quad {
                GuiQuad::Sprite { region, .. } => Some(region),
                _ => None,
            })
            .collect();
        assert!(names.contains(&"hud/heart/container_blinking"));
        assert!(names.contains(&"hud/heart/full_blinking"));
        assert!(names.contains(&"hud/heart/full"));

        assert_eq!(blink.observe(18, 125), (18, false));
    }
}
