use bevy::math::{IRect, IVec2};
use bevy::prelude::*;
use mcrs_minecraft_boss_bar::{
    BossBarColor, BossBarLook, BossBarName, BossBarProgress, BossBarStyle,
};
use mcrs_minecraft_client_world::{BossBarArrival, BossBarMotion};
use mcrs_minecraft_font::{ClientLanguage, Font, text_spans};
use mcrs_minecraft_gui_atlas::{StitchRequest, StitchRequests};
use mcrs_minecraft_gui_primitives::draw_centered_text;
use mcrs_minecraft_gui_scene::{
    GuiBand, GuiLayer, GuiPhase, GuiQuad, GuiSize, QuadSink, WHITE, gui_clock, layer_stale, sprite,
};
use mcrs_minecraft_gui_screen::HidesHud;
use mcrs_minecraft_gui_slots::redraws_on;
use mcrs_minecraft_resource::ResourceLocation;

use crate::hud_visibility::{HudVisibility, hud_hidden};

const BAR_SIZE: IVec2 = IVec2::new(182, 5);
const FIRST_BAR_TOP: i32 = 12;
const BAR_SPACING: i32 = 19;
const NAME_ABOVE_BAR: i32 = 9;

const COLORS: [BossBarColor; 7] = [
    BossBarColor::Pink,
    BossBarColor::Blue,
    BossBarColor::Red,
    BossBarColor::Green,
    BossBarColor::Yellow,
    BossBarColor::Purple,
    BossBarColor::White,
];
const STYLES: [BossBarStyle; 5] = [
    BossBarStyle::Progress,
    BossBarStyle::Notched6,
    BossBarStyle::Notched10,
    BossBarStyle::Notched12,
    BossBarStyle::Notched20,
];

pub struct BossBarHudPlugin;

impl Plugin for BossBarHudPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut().spawn(BossBarLayer);
        app.world_mut()
            .get_resource_or_init::<StitchRequests>()
            .extend(boss_bar_stitch_requests());
        app.add_systems(
            PostUpdate,
            draw_boss_bars
                .run_if(
                    layer_stale::<BossBarLayer>()
                        .or_else(resource_exists_and_changed::<HudVisibility>)
                        .or_else(resource_exists_and_changed::<ClientLanguage>)
                        .or_else(redraws_on::<(BossBarName, BossBarMotion, BossBarLook, HidesHud)>),
                )
                .in_set(GuiPhase::Draw),
        );
    }
}

#[derive(Component, Default)]
#[require(GuiLayer = GuiLayer::new(GuiBand::Hud, 3))]
struct BossBarLayer;

type Bar = (
    &'static BossBarName,
    &'static BossBarProgress,
    &'static BossBarMotion,
    &'static BossBarLook,
);

#[derive(Clone, Copy)]
struct BarSprites {
    background: &'static str,
    progress: &'static str,
}

macro_rules! bar_sprites {
    ($name:literal) => {
        BarSprites {
            background: concat!("boss_bar/", $name, "_background"),
            progress: concat!("boss_bar/", $name, "_progress"),
        }
    };
}

const fn color_sprites(color: BossBarColor) -> BarSprites {
    match color {
        BossBarColor::Pink => bar_sprites!("pink"),
        BossBarColor::Blue => bar_sprites!("blue"),
        BossBarColor::Red => bar_sprites!("red"),
        BossBarColor::Green => bar_sprites!("green"),
        BossBarColor::Yellow => bar_sprites!("yellow"),
        BossBarColor::Purple => bar_sprites!("purple"),
        BossBarColor::White => bar_sprites!("white"),
    }
}

const fn style_sprites(style: BossBarStyle) -> Option<BarSprites> {
    match style {
        BossBarStyle::Progress => None,
        BossBarStyle::Notched6 => Some(bar_sprites!("notched_6")),
        BossBarStyle::Notched10 => Some(bar_sprites!("notched_10")),
        BossBarStyle::Notched12 => Some(bar_sprites!("notched_12")),
        BossBarStyle::Notched20 => Some(bar_sprites!("notched_20")),
    }
}

fn boss_bar_sprites() -> impl Iterator<Item = &'static str> {
    COLORS
        .into_iter()
        .map(color_sprites)
        .chain(STYLES.into_iter().filter_map(style_sprites))
        .flat_map(|sprites| [sprites.background, sprites.progress])
}

fn boss_bar_stitch_requests() -> impl Iterator<Item = StitchRequest> {
    boss_bar_sprites()
        .filter_map(|path| ResourceLocation::new("minecraft", path).ok())
        .filter_map(StitchRequest::sprite)
}

fn draw_boss_bars(
    arrivals: Query<(&BossBarArrival, Entity)>,
    bars: Query<Bar>,
    time: Res<Time<Real>>,
    (hud, hides_hud): (Option<Res<HudVisibility>>, Query<(), With<HidesHud>>),
    (font, language, size): (Option<Res<Font>>, Option<Res<ClientLanguage>>, Res<GuiSize>),
    mut order: Local<Vec<(BossBarArrival, Entity)>>,
    mut layer: Single<&mut GuiLayer, With<BossBarLayer>>,
) {
    let mut out = layer.redraw();
    if hud_hidden(hud.as_deref()) || !hides_hud.is_empty() {
        return;
    }
    order.clear();
    order.extend(arrivals.iter().map(|(&arrival, bar)| (arrival, bar)));
    order.sort_unstable();
    let now = time.elapsed();
    let mut moving = false;
    for (index, &(_, bar)) in order.iter().enumerate() {
        let Some(at) = bar_corner(index, *size) else {
            break;
        };
        let Ok((name, progress, motion, look)) = bars.get(bar) else {
            continue;
        };
        moving |= motion.is_moving(now);
        let filled = filled_columns(motion.shown(*progress, now));
        push_boss_bar(at, *look, filled, &mut out);
        if let (Some(font), Some(language)) = (font.as_deref(), language.as_deref()) {
            push_boss_bar_name(at, name, *size, font, language, &mut out);
        }
    }
    if moving {
        layer.redraw_at(gui_clock(&time));
    }
}

fn bar_corner(index: usize, size: GuiSize) -> Option<IVec2> {
    let below_first = i32::try_from(index).ok()?.checked_mul(BAR_SPACING)?;
    let top = FIRST_BAR_TOP.checked_add(below_first)?;
    (index == 0 || top < size.height / 3).then(|| IVec2::new(size.width / 2 - BAR_SIZE.x / 2, top))
}

fn filled_columns(shown: f32) -> i32 {
    if shown > 0.0 {
        1 + ((BAR_SIZE.x - 1) as f32 * shown) as i32
    } else {
        0
    }
}

fn push_boss_bar(at: IVec2, look: BossBarLook, filled: i32, out: &mut impl QuadSink) {
    let color = color_sprites(look.color);
    let style = style_sprites(look.style);
    let layers = [Some(color), style];
    for sprites in layers.into_iter().flatten() {
        out.push(sprite(at, BAR_SIZE, sprites.background));
    }
    if filled > 0 {
        out.push(GuiQuad::Clip {
            rect: IRect::from_corners(at, at + IVec2::new(filled, BAR_SIZE.y)),
        });
        for sprites in layers.into_iter().flatten() {
            out.push(sprite(at, BAR_SIZE, sprites.progress));
        }
        out.push(GuiQuad::EndClip);
    }
}

fn push_boss_bar_name(
    at: IVec2,
    name: &BossBarName,
    size: GuiSize,
    font: &Font,
    language: &ClientLanguage,
    out: &mut impl QuadSink,
) {
    let spans = text_spans(&name.0, language, WHITE);
    draw_centered_text(font, size.width / 2, at.y - NAME_ABOVE_BAR, &spans, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_filled_columns_show_each_progress_above_zero() {
        let cases = [
            (0.0, 0),
            (0.001, 1),
            (0.005, 1),
            (0.006, 2),
            (0.5, 91),
            (0.994, 180),
            (0.995, 181),
            (0.999, 181),
            (1.0, 182),
        ];
        for (shown, columns) in cases {
            assert_eq!(filled_columns(shown), columns, "{shown}");
        }
    }

    #[test]
    fn the_stack_ends_at_a_third_of_the_screen() {
        for (height, bars) in [(240, 4), (266, 4), (267, 5), (480, 8), (1, 1)] {
            let size = GuiSize {
                width: 427,
                height,
                scale: 1,
                framebuffer: UVec2::ONE,
            };
            let drawn = (0..20).map_while(|index| bar_corner(index, size)).count();
            assert_eq!(drawn, bars, "{height}");
        }
    }
}
