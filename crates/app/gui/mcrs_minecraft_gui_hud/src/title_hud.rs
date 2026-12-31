use bevy::prelude::*;
use mcrs_minecraft_client_chat::{ChatOptions, TitleTextChanged, Titles};
use mcrs_minecraft_client_options::TextBackground;
use mcrs_minecraft_font::{ClientLanguage, Font, text_spans};
use mcrs_minecraft_gui_primitives::draw_scaled_text;
use mcrs_minecraft_gui_scene::{
    GuiBand, GuiLayer, GuiPhase, GuiQuad, GuiSize, QuadSink, WHITE, layer_stale,
};
use mcrs_minecraft_gui_screen::HidesHud;
use mcrs_minecraft_gui_slots::redraws_on;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_registries::Named;

use crate::hud_visibility::hud_blocked;
use mcrs_minecraft_client_session::HudVisibility;

const SMALLEST_TEXT_OPACITY: u8 = 26;

pub struct TitleHudPlugin;

impl Plugin for TitleHudPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut().spawn(TitleLayer);
        app.add_message::<TitleTextChanged>().add_systems(
            PostUpdate,
            draw_titles
                .run_if(
                    title_drawing_moves
                        .or_else(layer_stale::<TitleLayer>())
                        .or_else(resource_exists_and_changed::<HudVisibility>)
                        .or_else(resource_exists_and_changed::<ClientLanguage>)
                        .or_else(redraws_on::<(HidesHud,)>)
                        .or_else(on_message::<TitleTextChanged>),
                )
                .in_set(GuiPhase::Draw),
        );
    }
}

#[derive(Component, Default)]
#[require(GuiLayer = GuiLayer::new(GuiBand::Hud, 4))]
struct TitleLayer;

#[derive(Clone, Copy)]
enum TitleLine {
    Title,
    Subtitle,
}

#[derive(Clone, Copy, PartialEq)]
struct TitleLook {
    opacity: u8,
    backdrop: Option<f32>,
}

fn backdrop_opacity(options: Option<&ChatOptions>) -> Option<f32> {
    let options = options?;
    match options.text_background {
        TextBackground::Chat => None,
        TextBackground::Everywhere => Some(options.text_background_opacity),
    }
}

fn partial_tick(fixed: Option<&Time<Fixed>>) -> f32 {
    fixed.map_or(1.0, Time::<Fixed>::overstep_fraction)
}

fn title_drawing_moves(
    titles: Option<Res<Titles>>,
    options: Option<Res<ChatOptions>>,
    fixed: Option<Res<Time<Fixed>>>,
    mut drawn: Local<Option<TitleLook>>,
) -> bool {
    let next = titles
        .as_deref()
        .and_then(|titles| titles.0.shown(partial_tick(fixed.as_deref())))
        .map(|shown| TitleLook {
            opacity: shown.opacity,
            backdrop: backdrop_opacity(options.as_deref()),
        });
    core::mem::replace(&mut *drawn, next) != next
}

fn draw_titles(
    (titles, options): (Option<Res<Titles>>, Option<Res<ChatOptions>>),
    fixed: Option<Res<Time<Fixed>>>,
    (hud, hides_hud): (Option<Res<HudVisibility>>, Query<(), With<HidesHud>>),
    (font, language, size): (Option<Res<Font>>, Option<Res<ClientLanguage>>, Res<GuiSize>),
    mut layer: Single<&mut GuiLayer, With<TitleLayer>>,
) {
    let mut out = layer.redraw();
    if hud_blocked(hud.as_deref(), &hides_hud) {
        return;
    }
    let (Some(titles), Some(font), Some(language)) = (titles, font, language) else {
        return;
    };
    let Some(shown) = titles.0.shown(partial_tick(fixed.as_deref())) else {
        return;
    };
    let look = TitleLook {
        opacity: shown.opacity,
        backdrop: backdrop_opacity(options.as_deref()),
    };
    let lines = [
        (TitleLine::Title, Some(shown.title)),
        (TitleLine::Subtitle, shown.subtitle),
    ];
    for (line, text) in lines {
        if let Some(text) = text {
            push_title_line(line, text, look, *size, &font, &language, &mut out);
        }
    }
}

fn push_title_line(
    line: TitleLine,
    text: &Text<Named>,
    look: TitleLook,
    size: GuiSize,
    font: &Font,
    language: &ClientLanguage,
    out: &mut impl QuadSink,
) {
    let (scale, below_anchor) = match line {
        TitleLine::Title => (4, -40),
        TitleLine::Subtitle => (2, 10),
    };
    let spans = text_spans(text, language, WHITE);
    let width = font.width(&spans);
    let origin = IVec2::new(
        size.width / 2 - scale * (width / 2),
        size.height / 2 + below_anchor,
    );
    if let Some(backdrop) = look.backdrop
        && width > 0
    {
        let corner = origin - IVec2::splat(2 * scale);
        let alpha = backdrop * f32::from(look.opacity);
        out.push(GuiQuad::Fill {
            rect: IRect::from_corners(corner, corner + IVec2::new(width + 4, 13) * scale),
            color: (alpha as u32) << 24,
        });
    }
    if look.opacity >= SMALLEST_TEXT_OPACITY {
        let alpha = u32::from(look.opacity) << 24;
        draw_scaled_text(
            font,
            origin,
            &spans,
            scale as f32,
            |color| alpha | (color & 0x00FF_FFFF),
            out,
        );
    }
}
