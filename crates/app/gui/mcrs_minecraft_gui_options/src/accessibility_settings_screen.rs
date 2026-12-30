use bevy::prelude::*;
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_widget::{GuiInput, TooltipDelay, Widget, WidgetKind, WidgetValue};
use mcrs_minecraft_gui_geometry::{BUTTON_HEIGHT, BUTTON_WIDTH, GuiExtent, GuiRect};
use mcrs_minecraft_gui_screen::ScreenEntry;
use mcrs_minecraft_gui_screen::WorldPause;
use mcrs_minecraft_widget_kernel::{Slider, WidgetId};

use crate::controls_screen::ControlsScreen;
use crate::option_screen::{OptionInput, OptionLayout, OptionScreen};
use crate::option_sub_screen::{self, OptionList, option_sub_screen};
use crate::option_toggle::OptionToggle;
use mcrs_minecraft_font::{ClientLanguage, Font, Span};
use mcrs_minecraft_gui_menu::Menu;
use mcrs_minecraft_gui_menu::WidgetTooltip;
use mcrs_minecraft_gui_menu::{option_caption, widgets_of};
use mcrs_minecraft_gui_menu_draw::MenuLayer;
use mcrs_minecraft_gui_scene::WHITE;

pub(crate) const FOV_EFFECTS: WidgetId = WidgetId(3);
pub(crate) const CONTROLS: WidgetId = WidgetId(4);
pub(crate) const HIGH_CONTRAST_BLOCK_OUTLINE: WidgetId = WidgetId(5);

const TOGGLES: [OptionToggle; 1] = [OptionToggle::new(
    HIGH_CONTRAST_BLOCK_OUTLINE,
    "options.accessibility.high_contrast_block_outline",
    |options| &mut options.high_contrast_block_outline,
)];

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[require(ScreenEntry, MenuLayer, WorldPause = WorldPause::Pause)]
pub struct AccessibilitySettingsScreen;

pub(crate) fn accessibility_settings_screen(
    screen: GuiExtent,
    language: &ClientLanguage,
    font: &Font,
    options: &ClientOptions,
) -> Option<[Widget; 6]> {
    let [title, done] = option_sub_screen(
        screen,
        language,
        font,
        "options.accessibility.title",
        GuiExtent::new(BUTTON_WIDTH, BUTTON_HEIGHT),
    )?;
    let scale = options.fov_effect_scale;
    let mut fov_effects = Widget::new(
        FOV_EFFECTS,
        GuiRect::default(),
        fov_effects_caption(language, scale),
        WidgetKind::Slider(Slider::continuous(f64::from(scale).max(0.0).sqrt())),
    );
    fov_effects.tooltip = Some(TooltipDelay::default());
    let mut list = OptionList::new(screen);
    let [controls] = list.option_row([Widget::new(
        CONTROLS,
        GuiRect::default(),
        language.get("options.controls").to_owned(),
        WidgetKind::Button,
    )])?;
    let [fov_effects] = list.option_row([fov_effects])?;
    let [high_contrast] = list.option_row(TOGGLES.map(|toggle| {
        let mut button = toggle.button(language, options);
        button.tooltip = Some(TooltipDelay::default());
        button
    }))?;
    Some([
        title,
        list.into_widget(),
        controls,
        fov_effects,
        high_contrast,
        done,
    ])
}

fn tooltips(language: &ClientLanguage) -> Vec<WidgetTooltip> {
    [
        (FOV_EFFECTS, "options.fovEffectScale.tooltip"),
        (
            HIGH_CONTRAST_BLOCK_OUTLINE,
            "options.accessibility.high_contrast_block_outline.tooltip",
        ),
    ]
    .into_iter()
    .map(|(widget, key)| WidgetTooltip {
        widget,
        text: vec![Span::new(language.get(key), WHITE)],
    })
    .collect()
}

fn fov_effects_caption(language: &ClientLanguage, scale: f32) -> String {
    if scale == 0.0 {
        return option_caption(
            language,
            "options.generic_value",
            "options.fovEffectScale",
            language.get("options.off"),
        );
    }
    let percent = (f64::from(scale) * 100.0).trunc();
    option_caption(
        language,
        "options.percent_value",
        "options.fovEffectScale",
        &percent.to_string(),
    )
}

impl OptionScreen for AccessibilitySettingsScreen {
    const DONE: WidgetId = option_sub_screen::DONE;
    const TOGGLES: &'static [OptionToggle] = &TOGGLES;

    fn menu(layout: OptionLayout, extent: GuiExtent, input: GuiInput) -> Option<Menu> {
        let widgets =
            accessibility_settings_screen(extent, layout.language, layout.font, layout.options)?;
        let mut menu = Menu::new(widgets_of(extent, input, widgets)?);
        menu.tooltips = tooltips(layout.language);
        Some(menu)
    }

    fn write_option(options: &mut ClientOptions, widget: &Widget, _input: OptionInput) {
        if let (FOV_EFFECTS, Some(WidgetValue::Number(position))) = (widget.id(), widget.value()) {
            options.fov_effect_scale = (position * position) as f32;
        }
    }

    fn open(widget: WidgetId, mut commands: Commands) -> bool {
        if widget != CONTROLS {
            return false;
        }
        commands.spawn(ControlsScreen);
        true
    }
}
