use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::prelude::*;
use mcrs_minecraft_client_options::{
    BlendRadius, ClientOptions, MAX_FRAMERATE_RANGE, MAX_FRAMERATE_STEP,
    MENU_BACKGROUND_BLUR_RANGE, SIMULATION_DISTANCE_RANGE, VIEW_DISTANCE_DEFAULT,
    VIEW_DISTANCE_RANGE,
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
use crate::option_toggle::OptionToggle;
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
pub(crate) const BIOME_BLEND: WidgetId = WidgetId(17);

const TOGGLES: [OptionToggle; 6] = [
    OptionToggle::new(VSYNC, "options.vsync", |options| &mut options.vsync),
    OptionToggle::new(FULLSCREEN, "options.fullscreen", |options| {
        &mut options.fullscreen
    }),
    OptionToggle::new(SMOOTH_LIGHTING, "options.ao", |options| {
        &mut options.smooth_light
    }),
    OptionToggle {
        id: CLOUDS,
        name_key: "options.renderClouds",
        on_key: "options.clouds.fancy",
        option: |options| &mut options.clouds,
    },
    OptionToggle::new(IMPROVED_FOG, "options.improvedFog", |options| {
        &mut options.improved_fog
    }),
    OptionToggle::new(
        IMPROVED_TRANSPARENCY,
        "options.improvedTransparency",
        |options| &mut options.improved_transparency,
    ),
];

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[require(ScreenEntry, MenuLayer, WorldPause = WorldPause::Pause)]
pub struct VideoSettingsScreen;

pub(crate) fn video_settings_screen(
    screen: GuiExtent,
    language: &ClientLanguage,
    font: &Font,
    options: &ClientOptions,
    max_gui_scale: u32,
) -> Option<[Widget; 18]> {
    let [title, done] = option_sub_screen(
        screen,
        language,
        font,
        "options.videoTitle",
        GuiExtent::new(DONE_BUTTON_WIDTH, BUTTON_HEIGHT),
    )?;
    let [
        vsync,
        fullscreen,
        smooth_lighting,
        clouds,
        improved_fog,
        improved_transparency,
    ] = TOGGLES.map(|toggle| toggle.button(language, options));
    let mut list = OptionList::new(screen);
    let [
        display,
        max_framerate,
        vsync,
        gui_scale,
        fullscreen,
        brightness,
    ] = display_widgets(
        &mut list,
        language,
        font,
        options,
        max_gui_scale,
        [vsync, fullscreen],
    )?;
    let [
        quality,
        biome_blend,
        render_distance,
        simulation_distance,
        smooth_lighting,
        clouds,
        menu_background_blur,
        improved_fog,
        improved_transparency,
    ] = quality_widgets(
        &mut list,
        language,
        font,
        options,
        [smooth_lighting, clouds, improved_fog, improved_transparency],
    )?;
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
        biome_blend,
        render_distance,
        simulation_distance,
        smooth_lighting,
        clouds,
        menu_background_blur,
        improved_fog,
        improved_transparency,
        done,
    ])
}

fn display_widgets(
    list: &mut OptionList,
    language: &ClientLanguage,
    font: &Font,
    options: &ClientOptions,
    max_gui_scale: u32,
    [vsync, fullscreen]: [Widget; 2],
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
        vsync,
    ])?;
    let [gui_scale, fullscreen] = list.option_row([
        Widget::new(
            GUI_SCALE,
            GuiRect::default(),
            gui_scale_caption(language, options.gui_scale),
            WidgetKind::CycleButton(CycleButton::new(gui_scale_values, gui_scale_index)?),
        ),
        fullscreen,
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
    [
        smooth_lighting,
        clouds,
        mut improved_fog,
        mut improved_transparency,
    ]: [Widget; 4],
) -> Option<[Widget; 9]> {
    let view_distance = options.view_distance.unwrap_or(VIEW_DISTANCE_DEFAULT);
    let biome_blend_slider = Slider::range(
        0,
        i32::from(BlendRadius::MAX),
        i32::from(u8::from(options.biome_blend_radius)),
    )?;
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
    let [biome_blend, render_distance] = list.option_row([
        Widget::new(
            BIOME_BLEND,
            GuiRect::default(),
            biome_blend_caption(language, options.biome_blend_radius),
            WidgetKind::Slider(biome_blend_slider),
        ),
        Widget::new(
            RENDER_DISTANCE,
            GuiRect::default(),
            distance_caption(language, "options.renderDistance", i32::from(view_distance)),
            WidgetKind::Slider(render_distance_slider),
        ),
    ])?;
    let [simulation_distance, smooth_lighting] = list.option_row([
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
        smooth_lighting,
    ])?;
    let mut menu_background_blur = Widget::new(
        MENU_BACKGROUND_BLUR,
        GuiRect::default(),
        menu_background_blur_caption(language, options.menu_background_blur),
        WidgetKind::Slider(blur_slider),
    );
    menu_background_blur.tooltip = Some(TooltipDelay::default());
    improved_fog.tooltip = Some(TooltipDelay::default());
    let [clouds, menu_background_blur] = list.option_row([clouds, menu_background_blur])?;
    improved_transparency.tooltip = Some(TooltipDelay::default());
    let [improved_fog, improved_transparency] =
        list.option_row([improved_fog, improved_transparency])?;
    Some([
        quality,
        biome_blend,
        render_distance,
        simulation_distance,
        smooth_lighting,
        clouds,
        menu_background_blur,
        improved_fog,
        improved_transparency,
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

fn biome_blend_caption(language: &ClientLanguage, radius: BlendRadius) -> String {
    let side = u16::from(u8::from(radius)) * 2 + 1;
    let key = format!("options.biomeBlendRadius.{side}");
    let value = language.get(&key);
    option_caption(
        language,
        "options.generic_value",
        "options.biomeBlendRadius",
        value,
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

impl OptionScreen for VideoSettingsScreen {
    const DONE: WidgetId = option_sub_screen::DONE;
    const TOGGLES: &'static [OptionToggle] = &TOGGLES;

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
            (BIOME_BLEND, Some(WidgetValue::Int(radius))) => {
                if let Some(radius) = u8::try_from(radius)
                    .ok()
                    .and_then(|radius| BlendRadius::try_from(radius).ok())
                {
                    options.biome_blend_radius = radius;
                }
            }
            (MENU_BACKGROUND_BLUR, Some(WidgetValue::Int(radius))) => {
                if let Ok(radius) = u8::try_from(radius) {
                    options.menu_background_blur = radius;
                }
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
