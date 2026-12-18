use bevy::prelude::*;
use mcrs_minecraft_client_options::{ClientOptions, SoundCategory};
use mcrs_minecraft_client_widget::{GuiInput, Widget, WidgetKind, WidgetValue};
use mcrs_minecraft_gui_geometry::{BUTTON_HEIGHT, DONE_BUTTON_WIDTH, GuiExtent, GuiRect};
use mcrs_minecraft_gui_screen::{ScreenEntry, WorldPause};
use mcrs_minecraft_widget_kernel::{Slider, WidgetId};

use crate::option_screen::{OptionInput, OptionLayout, OptionScreen};
use crate::option_sub_screen::{self, OptionList, option_sub_screen};
use mcrs_minecraft_font::{ClientLanguage, Font};
use mcrs_minecraft_gui_menu::{Menu, option_caption, widgets_of};
use mcrs_minecraft_gui_menu_draw::MenuLayer;

pub(crate) const MASTER: WidgetId = WidgetId(3);
pub(crate) const MUSIC: WidgetId = WidgetId(4);
pub(crate) const RECORDS: WidgetId = WidgetId(5);
pub(crate) const WEATHER: WidgetId = WidgetId(6);
pub(crate) const BLOCKS: WidgetId = WidgetId(7);
pub(crate) const HOSTILE: WidgetId = WidgetId(8);
pub(crate) const NEUTRAL: WidgetId = WidgetId(9);
pub(crate) const PLAYERS: WidgetId = WidgetId(10);
pub(crate) const AMBIENT: WidgetId = WidgetId(11);

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[require(ScreenEntry, MenuLayer, WorldPause = WorldPause::Pause)]
pub struct SoundOptionsScreen;

pub(crate) fn sound_options_screen(
    screen: GuiExtent,
    language: &ClientLanguage,
    font: &Font,
    options: &ClientOptions,
) -> Option<[Widget; 12]> {
    let [title, done] = option_sub_screen(
        screen,
        language,
        font,
        "options.sounds.title",
        GuiExtent::new(DONE_BUTTON_WIDTH, BUTTON_HEIGHT),
    )?;
    let mut list = OptionList::new(screen);
    let slider = |id, category: SoundCategory| {
        let volume = options.sound_volumes.get(category);
        Widget::new(
            id,
            GuiRect::default(),
            sound_caption(language, category, volume),
            WidgetKind::Slider(Slider::continuous(f64::from(volume))),
        )
    };
    let [master] = list.option_row([slider(MASTER, SoundCategory::Master)])?;
    let [music, records] = list.option_row([
        slider(MUSIC, SoundCategory::Music),
        slider(RECORDS, SoundCategory::Records),
    ])?;
    let [weather, blocks] = list.option_row([
        slider(WEATHER, SoundCategory::Weather),
        slider(BLOCKS, SoundCategory::Blocks),
    ])?;
    let [hostile, neutral] = list.option_row([
        slider(HOSTILE, SoundCategory::Hostile),
        slider(NEUTRAL, SoundCategory::Neutral),
    ])?;
    let [players, ambient] = list.option_row([
        slider(PLAYERS, SoundCategory::Players),
        slider(AMBIENT, SoundCategory::Ambient),
    ])?;
    Some([
        title,
        list.into_widget(),
        master,
        music,
        records,
        weather,
        blocks,
        hostile,
        neutral,
        players,
        ambient,
        done,
    ])
}

fn sound_caption(language: &ClientLanguage, category: SoundCategory, volume: f32) -> String {
    let percent = (f64::from(volume.clamp(0.0, 1.0)) * 100.0).round() as u32;
    if percent == 0 {
        return option_caption(
            language,
            "options.generic_value",
            category.translation_key(),
            language.get("options.off"),
        );
    }
    option_caption(
        language,
        "options.percent_value",
        category.translation_key(),
        &percent.to_string(),
    )
}

fn category_for_widget(id: WidgetId) -> Option<SoundCategory> {
    Some(match id {
        MASTER => SoundCategory::Master,
        MUSIC => SoundCategory::Music,
        RECORDS => SoundCategory::Records,
        WEATHER => SoundCategory::Weather,
        BLOCKS => SoundCategory::Blocks,
        HOSTILE => SoundCategory::Hostile,
        NEUTRAL => SoundCategory::Neutral,
        PLAYERS => SoundCategory::Players,
        AMBIENT => SoundCategory::Ambient,
        _ => return None,
    })
}

impl OptionScreen for SoundOptionsScreen {
    const DONE: WidgetId = option_sub_screen::DONE;

    fn menu(layout: OptionLayout, extent: GuiExtent, input: GuiInput) -> Option<Menu> {
        let widgets = sound_options_screen(extent, layout.language, layout.font, layout.options)?;
        Some(Menu::new(widgets_of(extent, input, widgets)?))
    }

    fn write_option(options: &mut ClientOptions, widget: &Widget, _input: OptionInput) {
        if let Some(category) = category_for_widget(widget.id())
            && let Some(WidgetValue::Number(position)) = widget.value()
        {
            options
                .sound_volumes
                .set(category, (position as f32).clamp(0.0, 1.0));
        }
    }
}
