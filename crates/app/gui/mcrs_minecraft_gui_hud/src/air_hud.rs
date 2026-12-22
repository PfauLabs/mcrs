use bevy::math::IVec2;
use bevy::prelude::*;
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_client_world::{EyeInWater, GuiTick};
use mcrs_minecraft_damage::Air;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_gui_atlas::{StitchRequest, StitchRequests};
use mcrs_minecraft_gui_scene::{
    GuiBand, GuiLayer, GuiPhase, GuiSize, QuadSink, layer_stale, sprite,
};
use mcrs_minecraft_gui_screen::HidesHud;
use mcrs_minecraft_gui_slots::redraws_on;

use crate::health_hud::{ICON, food_column, shake};
use crate::hud_visibility::{HudVisibility, has_survival_hud, hud_blocked};

const ROW_ABOVE_BOTTOM: i32 = 49;
const BUBBLES: i32 = 10;
const BURST_TICKS: i32 = 2;

const FULL: &str = "hud/air";
const BURSTING: &str = "hud/air_bursting";
const EMPTY: &str = "hud/air_empty";

pub struct AirHudPlugin;

impl Plugin for AirHudPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut().spawn(AirLayer);
        app.world_mut()
            .get_resource_or_init::<StitchRequests>()
            .extend([FULL, BURSTING, EMPTY].map(|region| StitchRequest::Sprite { region }));
        app.add_systems(
            PostUpdate,
            (
                project_air_row
                    .run_if(
                        redraws_on::<(LocalPlayer, PlayerGameMode, Air, EyeInWater, HidesHud)>
                            .or_else(resource_exists_and_changed::<HudVisibility>),
                    )
                    .before(draw_air_row),
                draw_air_row
                    .run_if(
                        layer_stale::<AirLayer>()
                            .or_else(any_match_filter::<Changed<AirRow>>)
                            .or_else(resource_changed::<GuiTick>.and_then(out_of_air)),
                    )
                    .in_set(GuiPhase::Draw),
            ),
        );
    }
}

#[derive(Component, Default)]
#[require(GuiLayer = GuiLayer::new(GuiBand::Hud, 0), AirRow)]
struct AirLayer;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
enum AirRow {
    #[default]
    Hidden,
    Shown(Bubbles),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bubbles {
    full: i32,
    bursting: Option<i32>,
    last_filled: i32,
}

impl Bubbles {
    fn of(air: Air, eye_in_water: EyeInWater) -> Self {
        let max = i32::from(Air::MAX.ticks());
        let ticks = i32::from(air.ticks()).clamp(0, max);
        let place = |ticks: i32| ((ticks * BUBBLES) as f32 / max as f32).ceil() as i32;
        let blank_ticks = i32::from(eye_in_water.0 && ticks != 0);
        Self {
            full: place(ticks - BURST_TICKS),
            bursting: eye_in_water.0.then(|| place(ticks)),
            last_filled: place(ticks + blank_ticks),
        }
    }

    const fn all_empty(self) -> bool {
        self.last_filled == 0
    }
}

fn air_row(mode: PlayerGameMode, air: Air, eye_in_water: EyeInWater) -> AirRow {
    if has_survival_hud(mode.0) && (eye_in_water.0 || air.ticks() < Air::MAX.ticks()) {
        AirRow::Shown(Bubbles::of(air, eye_in_water))
    } else {
        AirRow::Hidden
    }
}

fn project_air_row(
    player: Query<(&PlayerGameMode, &Air, &EyeInWater), With<LocalPlayer>>,
    hides_hud: Query<(), With<HidesHud>>,
    hud: Option<Res<HudVisibility>>,
    mut row: Single<&mut AirRow, With<AirLayer>>,
) {
    let next = match player.single() {
        Ok((&mode, &air, &eye_in_water)) if !hud_blocked(hud.as_deref(), &hides_hud) => {
            air_row(mode, air, eye_in_water)
        }
        _ => AirRow::Hidden,
    };
    row.set_if_neq(next);
}

fn out_of_air(row: Single<&AirRow, With<AirLayer>>) -> bool {
    matches!(**row, AirRow::Shown(bubbles) if bubbles.all_empty())
}

fn draw_air_row(
    ticks: Res<GuiTick>,
    size: Res<GuiSize>,
    layer: Single<(&mut GuiLayer, &AirRow), With<AirLayer>>,
) {
    let (mut layer, row) = layer.into_inner();
    let mut out = layer.redraw();
    if let AirRow::Shown(bubbles) = *row {
        push_bubbles(bubbles, ticks.0, *size, &mut out);
    }
}

fn push_bubbles(bubbles: Bubbles, tick: u64, size: GuiSize, quads: &mut impl QuadSink) {
    let top = size.height - ROW_ABOVE_BOTTOM;
    let shaking = bubbles.all_empty() && tick.is_multiple_of(2);
    for place in 1..=BUBBLES {
        let (region, offset) = if place <= bubbles.full {
            (FULL, 0)
        } else if bubbles.bursting == Some(place) {
            (BURSTING, 0)
        } else if place > bubbles.last_filled {
            (EMPTY, if shaking { shake(tick, place) } else { 0 })
        } else {
            continue;
        };
        let at = IVec2::new(food_column(size, place - 1), top + offset);
        quads.push(sprite(at, ICON, region));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_game_mode::GameMode;
    use mcrs_minecraft_gui_fixtures::gui_test_app::layer_quads;
    use mcrs_minecraft_gui_scene::GuiQuad;

    fn hud_app() -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .insert_resource(GuiTick(1))
            .init_resource::<HudVisibility>()
            .insert_resource(GuiSize::of(UVec2::new(480, 270), 1))
            .add_plugins(AirHudPlugin);
        let player = app
            .world_mut()
            .spawn((
                LocalPlayer,
                PlayerGameMode(GameMode::Survival),
                Air::default(),
                EyeInWater(false),
            ))
            .id();
        (app, player)
    }

    fn drawn(app: &mut App) -> Vec<GuiQuad> {
        app.update();
        layer_quads::<AirLayer>(app)
    }

    fn row(places: &str) -> Vec<GuiQuad> {
        places
            .chars()
            .zip(0..)
            .filter_map(|(place, index)| {
                let region = match place {
                    'F' => FULL,
                    'B' => BURSTING,
                    'E' => EMPTY,
                    _ => return None,
                };
                Some(sprite(IVec2::new(322 - 8 * index, 221), ICON, region))
            })
            .collect()
    }

    #[test]
    fn cah_map_001_each_place_follows_the_air_and_the_eyes() {
        let (mut app, player) = hud_app();
        for (ticks, wet, places) in [
            (300, true, "FFFFFFFFFF"),
            (272, true, "FFFFFFFFFB"),
            (271, true, "FFFFFFFFFB"),
            (270, true, "FFFFFFFFF."),
            (269, true, "FFFFFFFFFE"),
            (150, true, "FFFFF.EEEE"),
            (149, true, "FFFFFEEEEE"),
            (30, true, "F.EEEEEEEE"),
            (2, true, "BEEEEEEEEE"),
            (1, true, "BEEEEEEEEE"),
            (0, true, "EEEEEEEEEE"),
            (-10, true, "EEEEEEEEEE"),
            (300, false, ""),
            (272, false, "FFFFFFFFF."),
            (271, false, "FFFFFFFFF."),
            (270, false, "FFFFFFFFFE"),
            (150, false, "FFFFFEEEEE"),
            (0, false, "EEEEEEEEEE"),
        ] {
            app.world_mut()
                .entity_mut(player)
                .insert((Air::new(ticks), EyeInWater(wet)));
            assert_eq!(drawn(&mut app), row(places), "air={ticks} wet={wet}");
        }
    }

    #[test]
    fn cah_show_001_the_mode_and_the_hidden_hud_gate_the_row() {
        let (mut app, player) = hud_app();
        app.world_mut().entity_mut(player).insert(Air::new(149));
        let full = row("FFFFFEEEEE");
        for (mode, expected) in [
            (GameMode::Survival, full.clone()),
            (GameMode::Creative, Vec::new()),
            (GameMode::Adventure, full.clone()),
            (GameMode::Spectator, Vec::new()),
            (GameMode::Survival, full.clone()),
        ] {
            app.world_mut()
                .entity_mut(player)
                .insert(PlayerGameMode(mode));
            assert_eq!(drawn(&mut app), expected, "{mode:?}");
        }
        app.insert_resource(HudVisibility::Hidden);
        assert_eq!(drawn(&mut app), Vec::new());
        app.insert_resource(HudVisibility::Shown);
        assert_eq!(drawn(&mut app), full);
        let screen = app.world_mut().spawn(HidesHud).id();
        assert_eq!(drawn(&mut app), Vec::new());
        app.world_mut().despawn(screen);
        assert_eq!(drawn(&mut app), full);
    }

    #[test]
    fn cah_fx_001_only_an_empty_row_shakes_on_even_ticks() {
        let (mut app, player) = hud_app();
        app.world_mut().entity_mut(player).insert(Air::new(0));
        let still = row("EEEEEEEEEE");
        let mut shaken = false;
        for tick in 1..=40 {
            app.insert_resource(GuiTick(tick));
            let quads = drawn(&mut app);
            if tick % 2 == 1 {
                assert_eq!(quads, still, "tick={tick}");
            }
            shaken |= quads != still;
        }
        assert!(shaken);
        app.world_mut().entity_mut(player).insert(Air::new(30));
        app.insert_resource(GuiTick(42));
        assert_eq!(drawn(&mut app), row("FEEEEEEEEE"));
    }
}
