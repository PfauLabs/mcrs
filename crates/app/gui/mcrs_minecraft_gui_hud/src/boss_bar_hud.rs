use bevy::math::IVec2;
use bevy::prelude::*;
use mcrs_minecraft_boss_bar::{BossBarLook, BossBarName, BossBarProgress};
use mcrs_minecraft_client_world::{BossBarArrival, BossBarMotion};
use mcrs_minecraft_font::{ClientLanguage, Font};
use mcrs_minecraft_gui_atlas::{StitchRequest, StitchRequests};
use mcrs_minecraft_gui_scene::{
    GuiBand, GuiLayer, GuiPhase, GuiSize, QuadSink, gui_clock, layer_stale,
};
use mcrs_minecraft_gui_screen::HidesHud;
use mcrs_minecraft_gui_slots::redraws_on;
use mcrs_minecraft_resource::ResourceLocation;

use crate::hud_visibility::{HudVisibility, hud_hidden};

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

const fn boss_bar_sprites() -> [&'static str; 0] {
    []
}

fn boss_bar_stitch_requests() -> impl Iterator<Item = StitchRequest> {
    boss_bar_sprites()
        .into_iter()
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

const fn bar_corner(_index: usize, _size: GuiSize) -> Option<IVec2> {
    None
}

const fn filled_columns(_shown: f32) -> i32 {
    0
}

fn push_boss_bar(_at: IVec2, _look: BossBarLook, _filled: i32, _out: &mut impl QuadSink) {}

fn push_boss_bar_name(
    _at: IVec2,
    _name: &BossBarName,
    _size: GuiSize,
    _font: &Font,
    _language: &ClientLanguage,
    _out: &mut impl QuadSink,
) {
}
