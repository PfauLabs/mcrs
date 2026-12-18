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
use mcrs_minecraft_font::{ClientLanguage, Font, Span};
use mcrs_minecraft_gui_menu::Menu;
use mcrs_minecraft_gui_menu::WidgetTooltip;
use mcrs_minecraft_gui_menu::option_caption;
use mcrs_minecraft_gui_menu::widgets_of;
use mcrs_minecraft_gui_menu_draw::MenuLayer;
use mcrs_minecraft_gui_scene::WHITE;

pub(crate) const FOV_EFFECTS: WidgetId = WidgetId(3);
pub(crate) const CONTROLS: WidgetId = WidgetId(4);
pub(crate) const DAMAGE_TILT: WidgetId = WidgetId(5);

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
        percent_or_off_caption(language, "options.fovEffectScale", scale),
        WidgetKind::Slider(Slider::continuous(f64::from(scale).max(0.0).sqrt())),
    );
    fov_effects.tooltip = Some(TooltipDelay::default());
    let mut damage_tilt = Widget::new(
        DAMAGE_TILT,
        GuiRect::default(),
        percent_or_off_caption(language, "options.damageTiltStrength", options.damage_tilt),
        WidgetKind::Slider(Slider::continuous(f64::from(options.damage_tilt))),
    );
    damage_tilt.tooltip = Some(TooltipDelay::default());
    let mut list = OptionList::new(screen);
    let [controls] = list.option_row([Widget::new(
        CONTROLS,
        GuiRect::default(),
        language.get("options.controls").to_owned(),
        WidgetKind::Button,
    )])?;
    let [fov_effects, damage_tilt] = list.option_row([fov_effects, damage_tilt])?;
    Some([
        title,
        list.into_widget(),
        controls,
        fov_effects,
        damage_tilt,
        done,
    ])
}

pub(crate) fn tooltips(language: &ClientLanguage) -> Vec<WidgetTooltip> {
    [
        (FOV_EFFECTS, "options.fovEffectScale.tooltip"),
        (DAMAGE_TILT, "options.damageTiltStrength.tooltip"),
    ]
    .into_iter()
    .map(|(widget, key)| WidgetTooltip {
        widget,
        text: vec![Span::new(language.get(key), WHITE)],
    })
    .collect()
}

fn percent_or_off_caption(language: &ClientLanguage, name_key: &str, value: f32) -> String {
    if value == 0.0 {
        return option_caption(
            language,
            "options.generic_value",
            name_key,
            language.get("options.off"),
        );
    }
    let percent = (f64::from(value) * 100.0).trunc();
    option_caption(
        language,
        "options.percent_value",
        name_key,
        &percent.to_string(),
    )
}

impl OptionScreen for AccessibilitySettingsScreen {
    const DONE: WidgetId = option_sub_screen::DONE;

    fn menu(layout: OptionLayout, extent: GuiExtent, input: GuiInput) -> Option<Menu> {
        let widgets =
            accessibility_settings_screen(extent, layout.language, layout.font, layout.options)?;
        let mut menu = Menu::new(widgets_of(extent, input, widgets)?);
        menu.tooltips = tooltips(layout.language);
        Some(menu)
    }

    fn write_option(options: &mut ClientOptions, widget: &Widget, _input: OptionInput) {
        match (widget.id(), widget.value()) {
            (FOV_EFFECTS, Some(WidgetValue::Number(position))) => {
                options.fov_effect_scale = (position * position) as f32;
            }
            (DAMAGE_TILT, Some(WidgetValue::Number(position))) => {
                options.damage_tilt = (position as f32).clamp(0.0, 1.0);
            }
            _ => {}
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
