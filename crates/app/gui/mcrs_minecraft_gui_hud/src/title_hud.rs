use bevy::prelude::*;
use mcrs_minecraft_client_chat::{TitleTextChanged, Titles};
use mcrs_minecraft_font::{ClientLanguage, Font};
use mcrs_minecraft_gui_scene::{GuiBand, GuiLayer, GuiPhase, GuiSize, QuadSink, layer_stale};
use mcrs_minecraft_gui_screen::HidesHud;
use mcrs_minecraft_gui_slots::redraws_on;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_registries::Named;

use crate::hud_visibility::{HudVisibility, hud_hidden};

pub struct TitleHudPlugin;

impl Plugin for TitleHudPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut().spawn(TitleLayer);
        app.add_message::<TitleTextChanged>().add_systems(
            PostUpdate,
            draw_titles
                .run_if(
                    layer_stale::<TitleLayer>()
                        .or_else(resource_exists_and_changed::<HudVisibility>)
                        .or_else(resource_exists_and_changed::<ClientLanguage>)
                        .or_else(redraws_on::<(HidesHud,)>)
                        .or_else(on_message::<TitleTextChanged>)
                        .or_else(title_opacity_moves),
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

fn partial_tick(fixed: Option<&Time<Fixed>>) -> f32 {
    fixed.map_or(1.0, Time::<Fixed>::overstep_fraction)
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn title_opacity_moves(
    titles: Option<Res<Titles>>,
    fixed: Option<Res<Time<Fixed>>>,
    mut drawn: Local<Option<u8>>,
) -> bool {
    let next = titles
        .as_deref()
        .and_then(|titles| titles.0.shown(partial_tick(fixed.as_deref())))
        .map(|shown| shown.opacity);
    core::mem::replace(&mut *drawn, next) != next
}

fn draw_titles(
    titles: Option<Res<Titles>>,
    fixed: Option<Res<Time<Fixed>>>,
    (hud, hides_hud): (Option<Res<HudVisibility>>, Query<(), With<HidesHud>>),
    (font, language, size): (Option<Res<Font>>, Option<Res<ClientLanguage>>, Res<GuiSize>),
    mut layer: Single<&mut GuiLayer, With<TitleLayer>>,
) {
    let mut out = layer.redraw();
    if hud_hidden(hud.as_deref()) || !hides_hud.is_empty() {
        return;
    }
    let (Some(titles), Some(font), Some(language)) = (titles, font, language) else {
        return;
    };
    let Some(shown) = titles.0.shown(partial_tick(fixed.as_deref())) else {
        return;
    };
    let lines = [
        (TitleLine::Title, Some(shown.title)),
        (TitleLine::Subtitle, shown.subtitle),
    ];
    for (line, text) in lines {
        if let Some(text) = text {
            push_title_line(line, text, shown.opacity, *size, &font, &language, &mut out);
        }
    }
}

fn push_title_line(
    _line: TitleLine,
    _text: &Text<Named>,
    _opacity: u8,
    _size: GuiSize,
    _font: &Font,
    _language: &ClientLanguage,
    _out: &mut impl QuadSink,
) {
}
