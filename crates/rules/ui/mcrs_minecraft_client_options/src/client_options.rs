use core::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use crate::OptionsError;

pub const FOV_RANGE: RangeInclusive<u8> = 30..=110;
pub const VIEW_DISTANCE_RANGE: RangeInclusive<u8> = 2..=96;
pub const VIEW_DISTANCE_DEFAULT: u8 = 32;
pub const MAX_FRAMERATE_RANGE: RangeInclusive<u16> = 10..=260;
pub const MAX_FRAMERATE_STEP: u16 = 10;
pub const SIMULATION_DISTANCE_RANGE: RangeInclusive<u8> = 5..=96;
pub const SIMULATION_DISTANCE_DEFAULT: u8 = 12;
pub const MENU_BACKGROUND_BLUR_RANGE: RangeInclusive<u8> = 0..=10;
pub const MENU_BACKGROUND_BLUR_DEFAULT: u8 = 5;
pub const BIOME_BLEND_RADIUS_RANGE: RangeInclusive<u8> = 0..=7;
pub const BIOME_BLEND_RADIUS_DEFAULT: u8 = 2;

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
    pub biome_blend_radius: u8,
    pub simulation_distance: u8,
    pub menu_background_blur: u8,
    pub operator_items_tab: bool,
    pub advanced_tooltips: bool,
    pub save_unsent_chats: bool,
    pub auto_suggest_commands: bool,
    pub text_background_opacity: f32,
    pub text_background: TextBackground,
    pub pause_on_lost_focus: bool,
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
            biome_blend_radius: BIOME_BLEND_RADIUS_DEFAULT,
            simulation_distance: SIMULATION_DISTANCE_DEFAULT,
            menu_background_blur: MENU_BACKGROUND_BLUR_DEFAULT,
            operator_items_tab: false,
            advanced_tooltips: false,
            save_unsent_chats: false,
            auto_suggest_commands: true,
            text_background_opacity: 0.5,
            text_background: TextBackground::default(),
            pause_on_lost_focus: true,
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
        if !BIOME_BLEND_RADIUS_RANGE.contains(&self.biome_blend_radius) {
            return Err(OptionsError::BiomeBlendRadius(self.biome_blend_radius));
        }
        if !(0.0..=1.0).contains(&self.text_background_opacity) {
            return Err(OptionsError::TextBackgroundOpacity(
                self.text_background_opacity,
            ));
        }
        Ok(())
    }

    pub fn take_changes(&mut self, before: &Self, after: &Self) -> bool {
        let Self {
            fov,
            fov_effect_scale,
            smooth_light,
            clouds,
            brightness,
            view_distance,
            gui_scale,
            sensitivity,
            vsync,
            fullscreen,
            max_framerate,
            improved_transparency,
            improved_fog,
            biome_blend_radius,
            simulation_distance,
            menu_background_blur,
            operator_items_tab,
            advanced_tooltips,
            save_unsent_chats,
            auto_suggest_commands,
            text_background_opacity,
            text_background,
            pause_on_lost_focus,
        } = *after;
        let kept = *self;
        take_change(&mut self.fov, before.fov, fov);
        take_change(
            &mut self.fov_effect_scale,
            before.fov_effect_scale,
            fov_effect_scale,
        );
        take_change(&mut self.smooth_light, before.smooth_light, smooth_light);
        take_change(&mut self.clouds, before.clouds, clouds);
        take_change(&mut self.brightness, before.brightness, brightness);
        take_change(&mut self.view_distance, before.view_distance, view_distance);
        take_change(&mut self.gui_scale, before.gui_scale, gui_scale);
        take_change(&mut self.sensitivity, before.sensitivity, sensitivity);
        take_change(&mut self.vsync, before.vsync, vsync);
        take_change(&mut self.fullscreen, before.fullscreen, fullscreen);
        take_change(&mut self.max_framerate, before.max_framerate, max_framerate);
        take_change(
            &mut self.improved_transparency,
            before.improved_transparency,
            improved_transparency,
        );
        take_change(&mut self.improved_fog, before.improved_fog, improved_fog);
        take_change(
            &mut self.biome_blend_radius,
            before.biome_blend_radius,
            biome_blend_radius,
        );
        take_change(
            &mut self.simulation_distance,
            before.simulation_distance,
            simulation_distance,
        );
        take_change(
            &mut self.menu_background_blur,
            before.menu_background_blur,
            menu_background_blur,
        );
        take_change(
            &mut self.operator_items_tab,
            before.operator_items_tab,
            operator_items_tab,
        );
        take_change(
            &mut self.advanced_tooltips,
            before.advanced_tooltips,
            advanced_tooltips,
        );
        take_change(
            &mut self.save_unsent_chats,
            before.save_unsent_chats,
            save_unsent_chats,
        );
        take_change(
            &mut self.auto_suggest_commands,
            before.auto_suggest_commands,
            auto_suggest_commands,
        );
        take_change(
            &mut self.text_background_opacity,
            before.text_background_opacity,
            text_background_opacity,
        );
        take_change(
            &mut self.text_background,
            before.text_background,
            text_background,
        );
        take_change(
            &mut self.pause_on_lost_focus,
            before.pause_on_lost_focus,
            pause_on_lost_focus,
        );
        *self != kept
    }
}

fn take_change<T: PartialEq>(kept: &mut T, before: T, after: T) {
    if before != after {
        *kept = after;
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
