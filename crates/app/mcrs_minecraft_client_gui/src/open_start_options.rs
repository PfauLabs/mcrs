use bevy::prelude::*;
use mcrs_minecraft_gui_screen::TopScreen;

use crate::title_screen::TitleScreen;
use mcrs_minecraft_gui_options::{AccessibilitySettingsScreen, OptionsScreen, VideoSettingsScreen};

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartOptions {
    Options,
    VideoSettings,
    AccessibilitySettings,
}

pub(crate) fn open_start_options(
    _title: Single<(), (With<TitleScreen>, With<TopScreen>)>,
    start: Res<StartOptions>,
    mut commands: Commands,
) {
    commands.spawn(OptionsScreen);
    match *start {
        StartOptions::Options => {}
        StartOptions::VideoSettings => {
            commands.spawn(VideoSettingsScreen);
        }
        StartOptions::AccessibilitySettings => {
            commands.spawn(AccessibilitySettingsScreen);
        }
    }
    commands.remove_resource::<StartOptions>();
}
