use core::fmt::Write as _;

use bevy::math::{IRect, IVec2};
use bevy::prelude::*;
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_experience::{Experience, points_for_level};
use mcrs_minecraft_font::{ClientLanguage, Font, GlyphStyle, Span};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_gui_atlas::{StitchRequest, StitchRequests};
use mcrs_minecraft_gui_primitives::{Shadow, draw_str, draw_text};
use mcrs_minecraft_gui_scene::{
    GuiBand, GuiLayer, GuiPhase, GuiQuad, GuiSize, QuadSink, layer_stale, sprite,
};
use mcrs_minecraft_gui_screen::HidesHud;
use mcrs_minecraft_gui_slots::redraws_on;
use mcrs_minecraft_resource::ResourceLocation;

use crate::hud_visibility::{HudVisibility, hud_hidden};

const BAR_WIDTH: i32 = 182;
const BAR_HEIGHT: i32 = 5;
const BAR_FILL_SCALE: f32 = 183.0;

const BACKGROUND_SPRITE: &str = "hud/experience_bar_background";
const PROGRESS_SPRITE: &str = "hud/experience_bar_progress";
const LEVEL_TRANSLATION_KEY: &str = "gui.experience.level";
const BAR_SIZE: IVec2 = IVec2::new(BAR_WIDTH, BAR_HEIGHT);
const BAR_TOP_ABOVE_BOTTOM: i32 = 29;
const LEVEL_TOP_ABOVE_BOTTOM: i32 = 35;
const LEVEL_TEXT_COLOR: u32 = 0xFF80_FF20;
const LEVEL_OUTLINE_COLOR: u32 = 0xFF00_0000;
const OUTLINE_OFFSETS: [IVec2; 4] = [
    IVec2::new(1, 0),
    IVec2::new(-1, 0),
    IVec2::new(0, 1),
    IVec2::new(0, -1),
];

pub struct ExperienceHudPlugin;

impl Plugin for ExperienceHudPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut().spawn(ExperienceLayer);
        app.world_mut()
            .get_resource_or_init::<StitchRequests>()
            .extend(experience_stitch_requests());
        app.add_systems(
            PostUpdate,
            draw_experience_hud
                .run_if(
                    layer_stale::<ExperienceLayer>()
                        .or_else(resource_exists_and_changed::<HudVisibility>)
                        .or_else(resource_exists_and_changed::<ClientLanguage>)
                        .or_else(redraws_on::<(LocalPlayer, Experience, PlayerGameMode, HidesHud)>)
                        .or_else(any_component_removed::<LocalPlayer>),
                )
                .in_set(GuiPhase::Draw),
        );
    }
}

#[derive(Component, Default)]
#[require(GuiLayer = GuiLayer::new(GuiBand::Hud, 1))]
struct ExperienceLayer;

fn fill_width(progress: f32) -> i32 {
    ((progress * BAR_FILL_SCALE) as i32).min(BAR_WIDTH)
}

const fn bar_visible(level: i32) -> bool {
    points_for_level(level) > 0
}

const fn level_text_visible(level: i32) -> bool {
    level > 0
}

fn experience_stitch_requests() -> impl Iterator<Item = StitchRequest> {
    [BACKGROUND_SPRITE, PROGRESS_SPRITE]
        .into_iter()
        .filter_map(|path| ResourceLocation::new("minecraft", path).ok())
        .filter_map(StitchRequest::sprite)
}

fn draw_experience_hud(
    player: Query<(&PlayerGameMode, &Experience), With<LocalPlayer>>,
    (hud, hides_hud): (Option<Res<HudVisibility>>, Query<(), With<HidesHud>>),
    (font, language, size): (Option<Res<Font>>, Option<Res<ClientLanguage>>, Res<GuiSize>),
    mut digits: Local<String>,
    mut colors: Local<Vec<u32>>,
    mut layer: Single<&mut GuiLayer, With<ExperienceLayer>>,
) {
    let mut out = layer.redraw();
    if hud_hidden(hud.as_deref()) || !hides_hud.is_empty() {
        return;
    }
    let Ok((mode, experience)) = player.single() else {
        return;
    };
    if !matches!(mode.0, GameMode::Survival | GameMode::Adventure) {
        return;
    }
    if bar_visible(experience.level) {
        push_experience_bar(experience.progress, *size, &mut out);
    }
    if let Some(font) = font.as_deref()
        && level_text_visible(experience.level)
    {
        push_level_number(
            experience.level,
            *size,
            font,
            language.as_deref(),
            &mut digits,
            &mut colors,
            &mut out,
        );
    }
}

fn push_experience_bar(progress: f32, size: GuiSize, out: &mut impl QuadSink) {
    let at = IVec2::new(
        (size.width - BAR_WIDTH) >> 1,
        size.height - BAR_TOP_ABOVE_BOTTOM,
    );
    out.push(sprite(at, BAR_SIZE, BACKGROUND_SPRITE));
    let width = fill_width(progress);
    if width > 0 {
        out.push(GuiQuad::Clip {
            rect: IRect::from_corners(at, at + IVec2::new(width, BAR_HEIGHT)),
        });
        out.push(sprite(at, BAR_SIZE, PROGRESS_SPRITE));
        out.push(GuiQuad::EndClip);
    }
}

fn push_level_number(
    level: i32,
    size: GuiSize,
    font: &Font,
    language: Option<&ClientLanguage>,
    digits: &mut String,
    colors: &mut Vec<u32>,
    out: &mut impl QuadSink,
) {
    digits.clear();
    let _ = write!(digits, "{level}");
    let custom = language
        .filter(|lang| lang.contains(LEVEL_TRANSLATION_KEY))
        .filter(|lang| lang.get(LEVEL_TRANSLATION_KEY) != "%s");
    let Some(lang) = custom else {
        let width = font.str_width(digits);
        let at = IVec2::new(
            (size.width - width) >> 1,
            size.height - LEVEL_TOP_ABOVE_BOTTOM,
        );
        draw_outlined_str(font, at, digits, out);
        return;
    };
    let mut spans = lang.translate(
        LEVEL_TRANSLATION_KEY,
        LEVEL_TEXT_COLOR,
        &[vec![Span::new(digits.clone(), LEVEL_TEXT_COLOR)]],
    );
    let width = font.width(&spans);
    let at = IVec2::new(
        (size.width - width) >> 1,
        size.height - LEVEL_TOP_ABOVE_BOTTOM,
    );
    draw_outlined_spans(font, at, &mut spans, colors, out);
}

fn draw_outlined_str(font: &Font, at: IVec2, text: &str, out: &mut impl QuadSink) {
    let base = at.as_vec2();
    for offset in OUTLINE_OFFSETS {
        draw_str(
            font,
            base + offset.as_vec2(),
            text,
            LEVEL_OUTLINE_COLOR,
            GlyphStyle::default(),
            Shadow::Omitted,
            out,
        );
    }
    draw_str(
        font,
        base,
        text,
        LEVEL_TEXT_COLOR,
        GlyphStyle::default(),
        Shadow::Omitted,
        out,
    );
}

fn draw_outlined_spans(
    font: &Font,
    at: IVec2,
    spans: &mut [Span],
    colors: &mut Vec<u32>,
    out: &mut impl QuadSink,
) {
    colors.clear();
    colors.extend(spans.iter().map(|span| span.color));
    for offset in OUTLINE_OFFSETS {
        for span in spans.iter_mut() {
            span.color = LEVEL_OUTLINE_COLOR;
        }
        draw_text(font, at + offset, spans, Shadow::Omitted, out);
    }
    for (span, &color) in spans.iter_mut().zip(colors.iter()) {
        span.color = color;
    }
    draw_text(font, at, spans, Shadow::Omitted, out);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_gui_primitives::gui_test_assets::corpus_font;

    fn gui_size(width: i32, height: i32) -> GuiSize {
        GuiSize {
            width,
            height,
            scale: 1,
            framebuffer: UVec2::new(width.unsigned_abs(), height.unsigned_abs()),
        }
    }

    fn hud_app(size: GuiSize, mode: GameMode, experience: Experience) -> App {
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .insert_resource(size)
            .insert_resource(HudVisibility::Shown)
            .insert_resource(corpus_font().clone())
            .add_plugins(ExperienceHudPlugin);
        app.world_mut()
            .spawn((LocalPlayer, PlayerGameMode(mode), experience));
        app
    }

    fn layer_quads(app: &mut App) -> Vec<GuiQuad> {
        app.world_mut()
            .query_filtered::<&GuiLayer, With<ExperienceLayer>>()
            .single(app.world())
            .unwrap()
            .quads()
            .to_vec()
    }

    #[test]
    fn bar_layout_centers_for_even_and_odd_widths_and_clips_without_stretching() {
        let bg = |x, y| {
            sprite(
                IVec2::new(x, y),
                IVec2::new(182, 5),
                "hud/experience_bar_background",
            )
        };
        let clipped_progress = |x, y, fill_right| {
            vec![
                bg(x, y),
                GuiQuad::Clip {
                    rect: IRect::new(x, y, fill_right, y + 5),
                },
                sprite(
                    IVec2::new(x, y),
                    IVec2::new(182, 5),
                    "hud/experience_bar_progress",
                ),
                GuiQuad::EndClip,
            ]
        };
        let cases = [
            (480, 270, 0.0, vec![bg(149, 241)]),
            (480, 270, 1.0 / 7.0, clipped_progress(149, 241, 175)),
            (480, 270, 6.0 / 7.0, clipped_progress(149, 241, 305)),
            (479, 270, 182.0 / 183.0, clipped_progress(148, 241, 330)),
            (479, 270, 1.0, clipped_progress(148, 241, 330)),
        ];
        for (width, height, progress, expected) in cases {
            let mut app = hud_app(
                gui_size(width, height),
                GameMode::Survival,
                Experience {
                    progress,
                    level: 0,
                    total: 0,
                },
            );
            app.update();
            assert_eq!(
                layer_quads(&mut app),
                expected,
                "{width}x{height} {progress}"
            );
        }
    }

    #[test]
    fn level_number_draws_four_cardinal_black_outlines_then_green_foreground() {
        let mut app = hud_app(
            gui_size(480, 270),
            GameMode::Survival,
            Experience {
                progress: 0.0,
                level: 12,
                total: 0,
            },
        );
        app.update();

        let font = corpus_font();
        let glyph = |x, y, glyph, color| GuiQuad::Glyph {
            pen: Vec2::new(x, y),
            glyph,
            image: font.glyph(glyph).image.unwrap(),
            color,
            style: GlyphStyle::default(),
            scale: 1.0,
        };
        assert_eq!(
            layer_quads(&mut app),
            [
                sprite(
                    IVec2::new(149, 241),
                    IVec2::new(182, 5),
                    "hud/experience_bar_background",
                ),
                glyph(235.0, 235.0, '1', 0xFF00_0000),
                glyph(241.0, 235.0, '2', 0xFF00_0000),
                glyph(233.0, 235.0, '1', 0xFF00_0000),
                glyph(239.0, 235.0, '2', 0xFF00_0000),
                glyph(234.0, 236.0, '1', 0xFF00_0000),
                glyph(240.0, 236.0, '2', 0xFF00_0000),
                glyph(234.0, 234.0, '1', 0xFF00_0000),
                glyph(240.0, 234.0, '2', 0xFF00_0000),
                glyph(234.0, 235.0, '1', 0xFF80_FF20),
                glyph(240.0, 235.0, '2', 0xFF80_FF20),
            ]
        );
    }

    #[test]
    fn visibility_follows_game_mode_level_f1_and_a_screen_that_hides_the_hud() {
        use GameMode::{Adventure, Creative, Spectator, Survival};
        use HudVisibility::{Hidden, Shown};
        let size = gui_size(480, 270);
        let cases = [
            (Survival, 5, Shown, false, true, true),
            (Adventure, 5, Shown, false, true, true),
            (Creative, 5, Shown, false, false, false),
            (Spectator, 5, Shown, false, false, false),
            (Survival, 5, Hidden, false, false, false),
            (Survival, 5, Shown, true, false, false),
            (Survival, -4, Shown, false, false, false),
            (Survival, -3, Shown, false, true, false),
            (Survival, 0, Shown, false, true, false),
        ];
        for (mode, level, hud, hides_hud, want_bar, want_text) in cases {
            let mut app = hud_app(
                size,
                mode,
                Experience {
                    progress: 0.5,
                    level,
                    total: 0,
                },
            );
            app.insert_resource(hud);
            if hides_hud {
                app.world_mut().spawn(HidesHud);
            }
            app.update();

            let quads = layer_quads(&mut app);
            let has_bar = quads.iter().any(|quad| {
                matches!(
                    quad,
                    GuiQuad::Sprite {
                        region: BACKGROUND_SPRITE,
                        ..
                    }
                )
            });
            let has_text = quads
                .iter()
                .any(|quad| matches!(quad, GuiQuad::Glyph { .. }));
            assert_eq!(
                (has_bar, has_text),
                (want_bar, want_text),
                "{mode:?} level={level} {hud:?} hides_hud={hides_hud}"
            );
        }
    }
}
