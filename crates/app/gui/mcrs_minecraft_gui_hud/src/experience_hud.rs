use bevy::math::{IRect, IVec2, Vec2};
use bevy::prelude::*;
use mcrs_minecraft_client_player::PlayerExperience;
use mcrs_minecraft_client_session::Player;
use mcrs_minecraft_font::{Font, Weight};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_gui_atlas::{StitchRequest, StitchRequests};
use mcrs_minecraft_gui_primitives::{Shadow, draw_str};
use mcrs_minecraft_gui_scene::{
    GuiBand, GuiLayer, GuiPhase, GuiQuad, GuiSize, QuadSink, layer_stale, sprite,
};
use mcrs_minecraft_gui_screen::HidesHud;
use mcrs_minecraft_gui_slots::redraws_on;
use mcrs_minecraft_resource::ResourceLocation;

use crate::hud_visibility::{HudVisibility, hud_hidden};

const BAR_WIDTH: i32 = 182;
const BAR_HEIGHT: i32 = 5;
const BAR_ABOVE_BOTTOM: i32 = 29;
const LEVEL_ABOVE_BOTTOM: i32 = 35;
const LEVEL_COLOR: u32 = 0xFF80_FF20;
const OUTLINE_COLOR: u32 = 0xFF00_0000;
const XP_SPRITES: [&str; 2] = [
    "minecraft:hud/experience_bar_background",
    "minecraft:hud/experience_bar_progress",
];

#[must_use]
pub fn progress_fill_width(progress: f32) -> i32 {
    if !progress.is_finite() {
        return 0;
    }
    ((progress.clamp(0.0, 1.0) * 183.0) as i32).clamp(0, BAR_WIDTH)
}

#[derive(Component, Default)]
#[require(GuiLayer = GuiLayer::new(GuiBand::Hud, 0))]
pub struct ExperienceLayer;

pub struct ExperienceHudPlugin;

impl Plugin for ExperienceHudPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut()
            .get_resource_or_init::<StitchRequests>()
            .extend(
                XP_SPRITES
                    .into_iter()
                    .filter_map(|path| ResourceLocation::new_static(path).ok())
                    .map(StitchRequest::Sprite),
            );
        app.world_mut().spawn(ExperienceLayer);
        app.add_systems(
            PostUpdate,
            draw_experience_hud
                .run_if(
                    layer_stale::<ExperienceLayer>()
                        .or_else(redraws_on::<(HidesHud,)>)
                        .or_else(resource_exists_and_changed::<HudVisibility>)
                        .or_else(resource_exists_and_changed::<Font>)
                        .or_else(
                            any_match_filter::<(
                                With<Player>,
                                Or<(Changed<PlayerGameMode>, Changed<PlayerExperience>)>,
                            )>,
                        )
                        .or_else(any_component_removed::<Player>)
                        .or_else(any_component_removed::<PlayerGameMode>)
                        .or_else(any_component_removed::<PlayerExperience>),
                )
                .in_set(GuiPhase::Draw),
        );
    }
}

fn draw_experience_hud(
    player: Query<(&PlayerGameMode, Option<&PlayerExperience>), With<Player>>,
    hides_hud: Query<(), With<HidesHud>>,
    hud: Option<Res<HudVisibility>>,
    font: Option<Res<Font>>,
    size: Res<GuiSize>,
    mut layer: Single<&mut GuiLayer, With<ExperienceLayer>>,
) {
    let mut out = layer.redraw();
    let Ok((mode, experience)) = player.single() else {
        return;
    };
    if !matches!(mode.0, GameMode::Survival | GameMode::Adventure)
        || !hides_hud.is_empty()
        || hud_hidden(hud.as_deref())
    {
        return;
    }
    let xp = experience.copied().unwrap_or_default();
    push_experience_bar(xp, *size, font.as_deref(), &mut out);
}

fn push_experience_bar(
    xp: PlayerExperience,
    size: GuiSize,
    font: Option<&Font>,
    quads: &mut impl QuadSink,
) {
    let left = (size.width - BAR_WIDTH) / 2;
    let top = size.height - BAR_ABOVE_BOTTOM;
    let origin = IVec2::new(left, top);
    let bar_size = IVec2::new(BAR_WIDTH, BAR_HEIGHT);
    quads.push(sprite(origin, bar_size, "hud/experience_bar_background"));

    let filled = progress_fill_width(xp.progress);
    if filled > 0 {
        quads.push(GuiQuad::Clip {
            rect: IRect::from_corners(origin, origin + IVec2::new(filled, BAR_HEIGHT)),
        });
        quads.push(sprite(origin, bar_size, "hud/experience_bar_progress"));
        quads.push(GuiQuad::EndClip);
    }

    if xp.level > 0
        && let Some(font) = font
    {
        let label = xp.level.to_string();
        let width = font.exact_str_width(&label).ceil() as i32;
        let x = ((size.width - width) / 2) as f32;
        let y = (size.height - LEVEL_ABOVE_BOTTOM) as f32;
        for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            draw_str(
                font,
                Vec2::new(x + dx, y + dy),
                &label,
                OUTLINE_COLOR,
                Weight::Regular,
                Shadow::Omitted,
                quads,
            );
        }
        draw_str(
            font,
            Vec2::new(x, y),
            &label,
            LEVEL_COLOR,
            Weight::Regular,
            Shadow::Omitted,
            quads,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_fill_width_matches_vanilla_183_scale() {
        assert_eq!(progress_fill_width(0.0), 0);
        assert_eq!(progress_fill_width(0.5), 91);
        assert_eq!(progress_fill_width(1.0), 182);
        assert_eq!(progress_fill_width(-0.5), 0);
        assert_eq!(progress_fill_width(f32::NAN), 0);
    }

    #[test]
    fn experience_bar_draws_background_and_clipped_progress_at_vanilla_coordinates() {
        let mut quads = Vec::new();
        push_experience_bar(
            PlayerExperience {
                progress: 0.5,
                level: 0,
                total: 3,
            },
            GuiSize {
                width: 427,
                height: 240,
                scale: 3,
                framebuffer: UVec2::new(1280, 720),
            },
            None,
            &mut quads,
        );
        assert_eq!(quads.len(), 4);
        assert_eq!(
            quads[0],
            sprite(
                IVec2::new(122, 211),
                IVec2::new(182, 5),
                "hud/experience_bar_background"
            )
        );
        assert_eq!(
            quads[1],
            GuiQuad::Clip {
                rect: IRect::from_corners(IVec2::new(122, 211), IVec2::new(213, 216))
            }
        );
        assert_eq!(
            quads[2],
            sprite(
                IVec2::new(122, 211),
                IVec2::new(182, 5),
                "hud/experience_bar_progress"
            )
        );
        assert_eq!(quads[3], GuiQuad::EndClip);
    }
}
