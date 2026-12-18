use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::prelude::*;
use mcrs_minecraft_client_options::{
    AttackIndicatorMode, CLOUD_DISTANCE_RANGE, ClientOptions, MAX_FRAMERATE_RANGE,
    MAX_FRAMERATE_STEP, MENU_BACKGROUND_BLUR_RANGE, ParticleLevel, SIMULATION_DISTANCE_RANGE,
    VIEW_DISTANCE_DEFAULT, VIEW_DISTANCE_RANGE,
};
use mcrs_minecraft_client_widget::{GuiInput, TooltipDelay, Widget, WidgetKind, WidgetValue};
use mcrs_minecraft_gui_geometry::{BUTTON_HEIGHT, DONE_BUTTON_WIDTH, GuiExtent, GuiRect};
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_screen::ScreenEntry;
use mcrs_minecraft_gui_screen::WorldPause;
use mcrs_minecraft_widget_kernel::KeyModifiers;
use mcrs_minecraft_widget_kernel::{CycleButton, Slider, WidgetId};

use crate::option_screen::{OptionInput, OptionLayout, OptionScreen};
use crate::option_sub_screen::{self, OptionList, option_sub_screen};
use mcrs_minecraft_font::{ClientLanguage, Font, Span};
use mcrs_minecraft_gui_menu::Menu;
use mcrs_minecraft_gui_menu::WidgetTooltip;
use mcrs_minecraft_gui_menu::modifiers;
use mcrs_minecraft_gui_menu::option_caption;
use mcrs_minecraft_gui_menu::widgets_of;
use mcrs_minecraft_gui_menu_draw::MenuLayer;
use mcrs_minecraft_gui_scene::WHITE;
use mcrs_minecraft_gui_screen::TopScreen;

pub(crate) const DISPLAY: WidgetId = WidgetId(3);
pub(crate) const GUI_SCALE: WidgetId = WidgetId(4);
pub(crate) const BRIGHTNESS: WidgetId = WidgetId(5);
pub(crate) const QUALITY: WidgetId = WidgetId(6);
pub(crate) const SMOOTH_LIGHTING: WidgetId = WidgetId(7);
pub(crate) const CLOUDS: WidgetId = WidgetId(8);
pub(crate) const MAX_FRAMERATE: WidgetId = WidgetId(9);
pub(crate) const VSYNC: WidgetId = WidgetId(10);
pub(crate) const FULLSCREEN: WidgetId = WidgetId(11);
pub(crate) const RENDER_DISTANCE: WidgetId = WidgetId(12);
pub(crate) const IMPROVED_TRANSPARENCY: WidgetId = WidgetId(13);
pub(crate) const SIMULATION_DISTANCE: WidgetId = WidgetId(14);
pub(crate) const MENU_BACKGROUND_BLUR: WidgetId = WidgetId(15);
pub(crate) const IMPROVED_FOG: WidgetId = WidgetId(16);
pub(crate) const VIEW_BOBBING: WidgetId = WidgetId(17);
pub(crate) const ENTITY_SHADOWS: WidgetId = WidgetId(18);
pub(crate) const PARTICLES: WidgetId = WidgetId(19);
pub(crate) const CLOUD_DISTANCE: WidgetId = WidgetId(20);
pub(crate) const ATTACK_INDICATOR: WidgetId = WidgetId(21);

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[require(ScreenEntry, MenuLayer, WorldPause = WorldPause::Pause)]
pub struct VideoSettingsScreen;

pub(crate) fn video_settings_screen(
    screen: GuiExtent,
    language: &ClientLanguage,
    font: &Font,
    options: &ClientOptions,
    max_gui_scale: u32,
) -> Option<[Widget; 22]> {
    let [title, done] = option_sub_screen(
        screen,
        language,
        font,
        "options.videoTitle",
        GuiExtent::new(DONE_BUTTON_WIDTH, BUTTON_HEIGHT),
    )?;
    let mut list = OptionList::new(screen);
    let [
        display,
        max_framerate,
        vsync,
        gui_scale,
        fullscreen,
        brightness,
    ] = display_widgets(&mut list, language, font, options, max_gui_scale)?;
    let [
        quality,
        render_distance,
        simulation_distance,
        smooth_lighting,
        clouds,
        menu_background_blur,
        improved_fog,
    ] = quality_widgets(&mut list, language, font, options)?;
    let [
        improved_transparency,
        view_bobbing,
        entity_shadows,
        particles,
        cloud_distance,
        attack_indicator,
    ] = detail_widgets(&mut list, language, options)?;
    Some([
        title,
        list.into_widget(),
        display,
        max_framerate,
        vsync,
        gui_scale,
        fullscreen,
        brightness,
        quality,
        render_distance,
        simulation_distance,
        smooth_lighting,
        clouds,
        menu_background_blur,
        improved_fog,
        improved_transparency,
        view_bobbing,
        entity_shadows,
        particles,
        cloud_distance,
        attack_indicator,
        done,
    ])
}

fn boolean_button(language: &ClientLanguage, id: WidgetId, name_key: &str, value: bool) -> Widget {
    Widget::new(
        id,
        GuiRect::default(),
        boolean_caption(language, name_key, value),
        WidgetKind::CycleButton(CycleButton::boolean(value)),
    )
}

fn display_widgets(
    list: &mut OptionList,
    language: &ClientLanguage,
    font: &Font,
    options: &ClientOptions,
    max_gui_scale: u32,
) -> Option<[Widget; 6]> {
    let gui_scale_values = usize::try_from(max_gui_scale).ok()?.checked_add(1)?;
    let gui_scale_index = usize::try_from(options.gui_scale.min(max_gui_scale)).ok()?;
    let framerate_slider = Slider::range(
        i32::from(MAX_FRAMERATE_RANGE.start() / MAX_FRAMERATE_STEP),
        i32::from(MAX_FRAMERATE_RANGE.end() / MAX_FRAMERATE_STEP),
        i32::from(options.max_framerate / MAX_FRAMERATE_STEP),
    )?;
    let display =
        list.section_label(DISPLAY, language.get("options.video.display.header"), font)?;
    let [max_framerate, vsync] = list.option_row([
        Widget::new(
            MAX_FRAMERATE,
            GuiRect::default(),
            max_framerate_caption(language, options.max_framerate),
            WidgetKind::Slider(framerate_slider),
        ),
        boolean_button(language, VSYNC, "options.vsync", options.vsync),
    ])?;
    let [gui_scale, fullscreen] = list.option_row([
        Widget::new(
            GUI_SCALE,
            GuiRect::default(),
            gui_scale_caption(language, options.gui_scale),
            WidgetKind::CycleButton(CycleButton::new(gui_scale_values, gui_scale_index)?),
        ),
        boolean_button(
            language,
            FULLSCREEN,
            "options.fullscreen",
            options.fullscreen,
        ),
    ])?;
    let [brightness] = list.option_row([Widget::new(
        BRIGHTNESS,
        GuiRect::default(),
        brightness_caption(language, options.brightness),
        WidgetKind::Slider(Slider::continuous(f64::from(options.brightness))),
    )])?;
    Some([
        display,
        max_framerate,
        vsync,
        gui_scale,
        fullscreen,
        brightness,
    ])
}

fn quality_widgets(
    list: &mut OptionList,
    language: &ClientLanguage,
    font: &Font,
    options: &ClientOptions,
) -> Option<[Widget; 7]> {
    let view_distance = options.view_distance.unwrap_or(VIEW_DISTANCE_DEFAULT);
    let render_distance_slider = Slider::range(
        i32::from(*VIEW_DISTANCE_RANGE.start()),
        i32::from(*VIEW_DISTANCE_RANGE.end()),
        i32::from(view_distance),
    )?;
    let simulation_slider = Slider::range(
        i32::from(*SIMULATION_DISTANCE_RANGE.start()),
        i32::from(*SIMULATION_DISTANCE_RANGE.end()),
        i32::from(options.simulation_distance),
    )?;
    let blur_slider = Slider::range(
        i32::from(*MENU_BACKGROUND_BLUR_RANGE.start()),
        i32::from(*MENU_BACKGROUND_BLUR_RANGE.end()),
        i32::from(options.menu_background_blur),
    )?;
    let quality =
        list.section_label(QUALITY, language.get("options.video.quality.header"), font)?;
    let [render_distance, simulation_distance] = list.option_row([
        Widget::new(
            RENDER_DISTANCE,
            GuiRect::default(),
            distance_caption(language, "options.renderDistance", i32::from(view_distance)),
            WidgetKind::Slider(render_distance_slider),
        ),
        Widget::new(
            SIMULATION_DISTANCE,
            GuiRect::default(),
            distance_caption(
                language,
                "options.simulationDistance",
                i32::from(options.simulation_distance),
            ),
            WidgetKind::Slider(simulation_slider),
        ),
    ])?;
    let [smooth_lighting, clouds] = list.option_row([
        boolean_button(
            language,
            SMOOTH_LIGHTING,
            "options.ao",
            options.smooth_light,
        ),
        Widget::new(
            CLOUDS,
            GuiRect::default(),
            clouds_caption(language, options.clouds),
            WidgetKind::CycleButton(CycleButton::new(2, usize::from(options.clouds))?),
        ),
    ])?;
    let mut menu_background_blur = Widget::new(
        MENU_BACKGROUND_BLUR,
        GuiRect::default(),
        menu_background_blur_caption(language, options.menu_background_blur),
        WidgetKind::Slider(blur_slider),
    );
    menu_background_blur.tooltip = Some(TooltipDelay::default());
    let mut improved_fog = boolean_button(
        language,
        IMPROVED_FOG,
        "options.improvedFog",
        options.improved_fog,
    );
    improved_fog.tooltip = Some(TooltipDelay::default());
    let [menu_background_blur, improved_fog] =
        list.option_row([menu_background_blur, improved_fog])?;
    Some([
        quality,
        render_distance,
        simulation_distance,
        smooth_lighting,
        clouds,
        menu_background_blur,
        improved_fog,
    ])
}

fn detail_widgets(
    list: &mut OptionList,
    language: &ClientLanguage,
    options: &ClientOptions,
) -> Option<[Widget; 6]> {
    let mut improved_transparency = boolean_button(
        language,
        IMPROVED_TRANSPARENCY,
        "options.improvedTransparency",
        options.improved_transparency,
    );
    improved_transparency.tooltip = Some(TooltipDelay::default());
    let view_bobbing = boolean_button(
        language,
        VIEW_BOBBING,
        "options.viewBobbing",
        options.view_bobbing,
    );
    let [improved_transparency, view_bobbing] =
        list.option_row([improved_transparency, view_bobbing])?;
    let [entity_shadows, particles] = list.option_row([
        boolean_button(
            language,
            ENTITY_SHADOWS,
            "options.entityShadows",
            options.entity_shadows,
        ),
        Widget::new(
            PARTICLES,
            GuiRect::default(),
            particles_caption(language, options.particles),
            WidgetKind::CycleButton(CycleButton::new(
                ParticleLevel::ALL.len(),
                options.particles.index(),
            )?),
        ),
    ])?;
    let cloud_slider = Slider::range(
        i32::from(*CLOUD_DISTANCE_RANGE.start()),
        i32::from(*CLOUD_DISTANCE_RANGE.end()),
        i32::from(options.cloud_distance),
    )?;
    let [cloud_distance, attack_indicator] = list.option_row([
        Widget::new(
            CLOUD_DISTANCE,
            GuiRect::default(),
            distance_caption(
                language,
                "options.renderCloudsDistance",
                i32::from(options.cloud_distance),
            ),
            WidgetKind::Slider(cloud_slider),
        ),
        Widget::new(
            ATTACK_INDICATOR,
            GuiRect::default(),
            attack_indicator_caption(language, options.attack_indicator),
            WidgetKind::CycleButton(CycleButton::new(
                AttackIndicatorMode::ALL.len(),
                options.attack_indicator.index(),
            )?),
        ),
    ])?;
    Some([
        improved_transparency,
        view_bobbing,
        entity_shadows,
        particles,
        cloud_distance,
        attack_indicator,
    ])
}

pub(crate) fn tooltips(language: &ClientLanguage) -> Vec<WidgetTooltip> {
    [
        (
            MENU_BACKGROUND_BLUR,
            "options.accessibility.menu_background_blurriness.tooltip",
        ),
        (IMPROVED_FOG, "options.improvedFog.tooltip"),
        (
            IMPROVED_TRANSPARENCY,
            "options.improvedTransparency.oitWithCloudsInFog.tooltip",
        ),
    ]
    .into_iter()
    .map(|(widget, key)| WidgetTooltip {
        widget,
        text: vec![Span::new(language.get(key), WHITE)],
    })
    .collect()
}

fn activated_gui_scale(stored: u32, max: u32, modifiers: KeyModifiers) -> u32 {
    if modifiers.shift {
        stored
            .checked_sub(1)
            .filter(|_| stored <= max)
            .unwrap_or(max)
    } else {
        stored
            .checked_add(1)
            .filter(|next| *next <= max)
            .unwrap_or(0)
    }
}

pub(crate) fn wheel_gui_scale(stored: u32, max: u32, y: f32) -> Option<u32> {
    let old = if stored == 0 {
        max.checked_add(1)?
    } else {
        stored
    };
    let new = if y > 0.0 {
        old.checked_add(1)?
    } else if y < 0.0 {
        old.checked_sub(1)?
    } else {
        return None;
    };
    (1..=max).contains(&new).then_some(new)
}

fn gui_scale_caption(language: &ClientLanguage, gui_scale: u32) -> String {
    let value = match gui_scale {
        0 => language.get("options.guiScale.auto").to_owned(),
        scale => scale.to_string(),
    };
    option_caption(
        language,
        "options.generic_value",
        "options.guiScale",
        &value,
    )
}

fn brightness_caption(language: &ClientLanguage, brightness: f32) -> String {
    let percent = (f64::from(brightness) * 100.0).trunc();
    let value = if percent == 0.0 {
        language.get("options.gamma.min").to_owned()
    } else if percent == 50.0 {
        language.get("options.gamma.default").to_owned()
    } else if percent == 100.0 {
        language.get("options.gamma.max").to_owned()
    } else {
        percent.to_string()
    };
    option_caption(language, "options.generic_value", "options.gamma", &value)
}

fn boolean_caption(language: &ClientLanguage, name_key: &str, value: bool) -> String {
    let value = if value { "options.on" } else { "options.off" };
    option_caption(
        language,
        "options.generic_value",
        name_key,
        language.get(value),
    )
}

fn max_framerate_caption(language: &ClientLanguage, max_framerate: u16) -> String {
    let value: String = if max_framerate == *MAX_FRAMERATE_RANGE.end() {
        language.get("options.framerateLimit.max").to_owned()
    } else {
        let frames = [vec![Span::new(max_framerate.to_string(), 0)]];
        language
            .translate("options.framerate", 0, &frames)
            .into_iter()
            .map(|span| span.text)
            .collect()
    };
    option_caption(
        language,
        "options.generic_value",
        "options.framerateLimit",
        &value,
    )
}

fn menu_background_blur_caption(language: &ClientLanguage, radius: u8) -> String {
    let value = match radius {
        0 => language.get("options.off").to_owned(),
        radius => radius.to_string(),
    };
    option_caption(
        language,
        "options.generic_value",
        "options.accessibility.menu_background_blurriness",
        &value,
    )
}

fn distance_caption(language: &ClientLanguage, name_key: &str, columns: i32) -> String {
    let chunks = [vec![Span::new(columns.to_string(), 0)]];
    let value: String = language
        .translate("options.chunks", 0, &chunks)
        .into_iter()
        .map(|span| span.text)
        .collect();
    option_caption(language, "options.generic_value", name_key, &value)
}

fn clouds_caption(language: &ClientLanguage, clouds: bool) -> String {
    let value = if clouds {
        "options.clouds.fancy"
    } else {
        "options.off"
    };
    option_caption(
        language,
        "options.generic_value",
        "options.renderClouds",
        language.get(value),
    )
}

fn particles_caption(language: &ClientLanguage, particles: ParticleLevel) -> String {
    let value = match particles {
        ParticleLevel::All => "options.particles.all",
        ParticleLevel::Decreased => "options.particles.decreased",
        ParticleLevel::Minimal => "options.particles.minimal",
    };
    option_caption(
        language,
        "options.generic_value",
        "options.particles",
        language.get(value),
    )
}

fn attack_indicator_caption(language: &ClientLanguage, mode: AttackIndicatorMode) -> String {
    let value = match mode {
        AttackIndicatorMode::Off => "options.off",
        AttackIndicatorMode::Crosshair => "options.attack.crosshair",
        AttackIndicatorMode::Hotbar => "options.attack.hotbar",
    };
    option_caption(
        language,
        "options.generic_value",
        "options.attackIndicator",
        language.get(value),
    )
}

impl OptionScreen for VideoSettingsScreen {
    const DONE: WidgetId = option_sub_screen::DONE;

    fn menu(layout: OptionLayout, extent: GuiExtent, input: GuiInput) -> Option<Menu> {
        let widgets = video_settings_screen(
            extent,
            layout.language,
            layout.font,
            layout.options,
            layout.max_gui_scale,
        )?;
        let mut menu = Menu::new(widgets_of(extent, input, widgets)?);
        menu.tooltips = tooltips(layout.language);
        Some(menu)
    }

    fn write_option(options: &mut ClientOptions, widget: &Widget, input: OptionInput) {
        match (widget.id(), widget.value()) {
            (BRIGHTNESS, Some(WidgetValue::Number(position))) => {
                options.brightness = position as f32;
            }
            (MAX_FRAMERATE, Some(WidgetValue::Int(steps))) => {
                if let Some(framerate) = u16::try_from(steps)
                    .ok()
                    .and_then(|steps| steps.checked_mul(MAX_FRAMERATE_STEP))
                {
                    options.max_framerate = framerate;
                }
            }
            (RENDER_DISTANCE, Some(WidgetValue::Int(columns))) => {
                if let Some(columns) = u8::try_from(columns).ok()
                    && columns != options.view_distance.unwrap_or(VIEW_DISTANCE_DEFAULT)
                {
                    options.view_distance = Some(columns);
                }
            }
            (SIMULATION_DISTANCE, Some(WidgetValue::Int(columns))) => {
                if let Ok(columns) = u8::try_from(columns) {
                    options.simulation_distance = columns;
                }
            }
            (MENU_BACKGROUND_BLUR, Some(WidgetValue::Int(radius))) => {
                if let Ok(radius) = u8::try_from(radius) {
                    options.menu_background_blur = radius;
                }
            }
            (CLOUD_DISTANCE, Some(WidgetValue::Int(columns))) => {
                if let Ok(columns) = u8::try_from(columns) {
                    options.cloud_distance = columns;
                }
            }
            (IMPROVED_FOG, Some(WidgetValue::Choice(_))) => {
                options.improved_fog = !options.improved_fog;
            }
            (VSYNC, Some(WidgetValue::Choice(_))) => options.vsync = !options.vsync,
            (FULLSCREEN, Some(WidgetValue::Choice(_))) => options.fullscreen = !options.fullscreen,
            (SMOOTH_LIGHTING, Some(WidgetValue::Choice(_))) => {
                options.smooth_light = !options.smooth_light;
            }
            (CLOUDS, Some(WidgetValue::Choice(_))) => options.clouds = !options.clouds,
            (IMPROVED_TRANSPARENCY, Some(WidgetValue::Choice(_))) => {
                options.improved_transparency = !options.improved_transparency;
            }
            (VIEW_BOBBING, Some(WidgetValue::Choice(_))) => {
                options.view_bobbing = !options.view_bobbing;
            }
            (ENTITY_SHADOWS, Some(WidgetValue::Choice(_))) => {
                options.entity_shadows = !options.entity_shadows;
            }
            (PARTICLES, Some(WidgetValue::Choice(index))) => {
                options.particles = ParticleLevel::from_index(index);
            }
            (ATTACK_INDICATOR, Some(WidgetValue::Choice(index))) => {
                options.attack_indicator = AttackIndicatorMode::from_index(index);
            }
            (GUI_SCALE, Some(WidgetValue::Choice(_))) => {
                options.gui_scale =
                    activated_gui_scale(options.gui_scale, input.max_gui_scale, input.modifiers);
            }
            _ => {}
        }
    }
}

pub(crate) fn ctrl_wheel_gui_scale(
    keys: Res<ButtonInput<KeyCode>>,
    mut scroll: ResMut<AccumulatedMouseScroll>,
    mut options: ResMut<ClientOptions>,
    menu: Option<Single<&mut Menu, With<TopScreen>>>,
    size: Res<GuiSize>,
) {
    if !modifiers(&keys).control || scroll.delta.y == 0.0 {
        return;
    }
    let y = std::mem::take(&mut scroll.delta.y);
    if let Some(scale) = wheel_gui_scale(
        options.gui_scale,
        GuiSize::auto_scale(size.framebuffer).get(),
        y,
    ) {
        options
            .reborrow()
            .map_unchanged(|options| &mut options.gui_scale)
            .set_if_neq(scale);
        if let Some(mut menu) = menu {
            menu.widgets.set_scroll_offset(option_sub_screen::LIST, 0.0);
        }
    }
}
