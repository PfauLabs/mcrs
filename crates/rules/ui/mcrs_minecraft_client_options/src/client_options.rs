use core::ops::RangeInclusive;

use mcrs_minecraft_core::MaxViewDistance;
use serde::{Deserialize, Serialize};

use crate::{BlendRadius, OptionsError};

pub const FOV_RANGE: RangeInclusive<u8> = 30..=110;
pub const VIEW_DISTANCE_RANGE: RangeInclusive<u8> =
    MaxViewDistance::MIN.columns()..=MaxViewDistance::MAX.columns();
pub const VIEW_DISTANCE_DEFAULT: u8 = 32;
pub const MAX_FRAMERATE_RANGE: RangeInclusive<u16> = 10..=260;
pub const MAX_FRAMERATE_STEP: u16 = 10;
pub const SIMULATION_DISTANCE_RANGE: RangeInclusive<u8> = 5..=96;
pub const SIMULATION_DISTANCE_DEFAULT: u8 = 12;
pub const MENU_BACKGROUND_BLUR_RANGE: RangeInclusive<u8> = 0..=10;
pub const MENU_BACKGROUND_BLUR_DEFAULT: u8 = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextBackground {
    #[default]
    Chat,
    Everywhere,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
#[serde(default, deny_unknown_fields)]
#[non_exhaustive]
pub struct ClientOptions {
    pub fov: u8,
    pub fov_effect_scale: f32,
    pub smooth_light: bool,
    pub clouds: bool,
    pub brightness: f32,
    pub view_distance: Option<u8>,
    pub gui_scale: u32,
    pub sensitivity: f32,
    pub vsync: bool,
    pub fullscreen: bool,
    pub max_framerate: u16,
    pub improved_transparency: bool,
    pub improved_fog: bool,
    pub biome_blend_radius: BlendRadius,
    pub simulation_distance: u8,
    pub menu_background_blur: u8,
    pub operator_items_tab: bool,
    pub advanced_tooltips: bool,
    pub save_unsent_chats: bool,
    pub auto_suggest_commands: bool,
    pub text_background_opacity: f32,
    pub text_background: TextBackground,
    pub pause_on_lost_focus: bool,
    pub high_contrast_block_outline: bool,
}

impl Default for ClientOptions {
    fn default() -> Self {
        Self {
            fov: 70,
            fov_effect_scale: 1.0,
            smooth_light: true,
            clouds: true,
            brightness: 0.5,
            view_distance: None,
            gui_scale: 0,
            sensitivity: 0.5,
            vsync: false,
            fullscreen: false,
            max_framerate: 120,
            improved_transparency: false,
            improved_fog: true,
            biome_blend_radius: BlendRadius::default(),
            simulation_distance: SIMULATION_DISTANCE_DEFAULT,
            menu_background_blur: MENU_BACKGROUND_BLUR_DEFAULT,
            operator_items_tab: false,
            advanced_tooltips: false,
            save_unsent_chats: false,
            auto_suggest_commands: true,
            text_background_opacity: 0.5,
            text_background: TextBackground::default(),
            pause_on_lost_focus: true,
            high_contrast_block_outline: false,
        }
    }
}

impl ClientOptions {
    pub fn validate(&self) -> Result<(), OptionsError> {
        if !FOV_RANGE.contains(&self.fov) {
            return Err(OptionsError::Fov(self.fov));
        }
        if !(0.0..=1.0).contains(&self.fov_effect_scale) {
            return Err(OptionsError::FovEffectScale(self.fov_effect_scale));
        }
        if !(0.0..=1.0).contains(&self.brightness) {
            return Err(OptionsError::Brightness(self.brightness));
        }
        if let Some(view) = self.view_distance
            && !VIEW_DISTANCE_RANGE.contains(&view)
        {
            return Err(OptionsError::ViewDistance(view));
        }
        if !(0.0..=1.0).contains(&self.sensitivity) {
            return Err(OptionsError::Sensitivity(self.sensitivity));
        }
        if !MAX_FRAMERATE_RANGE.contains(&self.max_framerate)
            || !self.max_framerate.is_multiple_of(MAX_FRAMERATE_STEP)
        {
            return Err(OptionsError::MaxFramerate(self.max_framerate));
        }
        if !SIMULATION_DISTANCE_RANGE.contains(&self.simulation_distance) {
            return Err(OptionsError::SimulationDistance(self.simulation_distance));
        }
        if !MENU_BACKGROUND_BLUR_RANGE.contains(&self.menu_background_blur) {
            return Err(OptionsError::MenuBackgroundBlur(self.menu_background_blur));
        }
        if !(0.0..=1.0).contains(&self.text_background_opacity) {
            return Err(OptionsError::TextBackgroundOpacity(
                self.text_background_opacity,
            ));
        }
        Ok(())
    }

    pub fn take_changes(&mut self, before: &Self, after: &Self) -> bool {
        let versions = [&*self, before, after];
        let merged = Self {
            fov: merged(versions, |options| options.fov),
            fov_effect_scale: merged(versions, |options| options.fov_effect_scale),
            smooth_light: merged(versions, |options| options.smooth_light),
            clouds: merged(versions, |options| options.clouds),
            brightness: merged(versions, |options| options.brightness),
            view_distance: merged(versions, |options| options.view_distance),
            gui_scale: merged(versions, |options| options.gui_scale),
            sensitivity: merged(versions, |options| options.sensitivity),
            vsync: merged(versions, |options| options.vsync),
            fullscreen: merged(versions, |options| options.fullscreen),
            max_framerate: merged(versions, |options| options.max_framerate),
            improved_transparency: merged(versions, |options| options.improved_transparency),
            improved_fog: merged(versions, |options| options.improved_fog),
            biome_blend_radius: merged(versions, |options| options.biome_blend_radius),
            simulation_distance: merged(versions, |options| options.simulation_distance),
            menu_background_blur: merged(versions, |options| options.menu_background_blur),
            operator_items_tab: merged(versions, |options| options.operator_items_tab),
            advanced_tooltips: merged(versions, |options| options.advanced_tooltips),
            save_unsent_chats: merged(versions, |options| options.save_unsent_chats),
            auto_suggest_commands: merged(versions, |options| options.auto_suggest_commands),
            text_background_opacity: merged(versions, |options| options.text_background_opacity),
            text_background: merged(versions, |options| options.text_background),
            pause_on_lost_focus: merged(versions, |options| options.pause_on_lost_focus),
            high_contrast_block_outline: merged(versions, |options| {
                options.high_contrast_block_outline
            }),
        };
        let changed = *self != merged;
        *self = merged;
        changed
    }
}

fn merged<T: PartialEq>(
    [kept, before, after]: [&ClientOptions; 3],
    field: impl Fn(&ClientOptions) -> T,
) -> T {
    let next = field(after);
    if field(before) == next {
        field(kept)
    } else {
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partial_file_keeps_the_defaults_and_a_range_error_names_its_field() {
        let options: ClientOptions = serde_json::from_str(r#"{"fov": 90}"#).unwrap();
        assert_eq!(options.fov, 90);
        assert_eq!(options.brightness, 0.5);
        assert_eq!(options.validate(), Ok(()));

        let out_of_range = [
            (
                ClientOptions {
                    fov: 111,
                    ..options
                },
                OptionsError::Fov(111),
            ),
            (
                ClientOptions {
                    sensitivity: 1.01,
                    ..options
                },
                OptionsError::Sensitivity(1.01),
            ),
            (
                ClientOptions {
                    max_framerate: 270,
                    ..options
                },
                OptionsError::MaxFramerate(270),
            ),
            (
                ClientOptions {
                    max_framerate: 125,
                    ..options
                },
                OptionsError::MaxFramerate(125),
            ),
            (
                ClientOptions {
                    simulation_distance: 4,
                    ..options
                },
                OptionsError::SimulationDistance(4),
            ),
            (
                ClientOptions {
                    menu_background_blur: 11,
                    ..options
                },
                OptionsError::MenuBackgroundBlur(11),
            ),
            (
                ClientOptions {
                    text_background_opacity: -0.1,
                    ..options
                },
                OptionsError::TextBackgroundOpacity(-0.1),
            ),
        ];
        for (options, error) in out_of_range {
            assert_eq!(options.validate(), Err(error));
        }
        assert!(serde_json::from_str::<ClientOptions>(r#"{"fog": 1}"#).is_err());
    }
}
