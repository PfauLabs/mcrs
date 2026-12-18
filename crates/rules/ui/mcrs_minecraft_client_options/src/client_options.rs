use core::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use crate::{KeyBinds, LanguageCode, OptionsError, SoundVolumes};

pub const FOV_RANGE: RangeInclusive<u8> = 30..=110;
pub const VIEW_DISTANCE_RANGE: RangeInclusive<u8> = 2..=96;
pub const VIEW_DISTANCE_DEFAULT: u8 = 32;
pub const MAX_FRAMERATE_RANGE: RangeInclusive<u16> = 10..=260;
pub const MAX_FRAMERATE_STEP: u16 = 10;
pub const SIMULATION_DISTANCE_RANGE: RangeInclusive<u8> = 5..=96;
pub const SIMULATION_DISTANCE_DEFAULT: u8 = 12;
pub const MENU_BACKGROUND_BLUR_RANGE: RangeInclusive<u8> = 0..=10;
pub const MENU_BACKGROUND_BLUR_DEFAULT: u8 = 5;
pub const CLOUD_DISTANCE_RANGE: RangeInclusive<u8> = 2..=128;
pub const CLOUD_DISTANCE_DEFAULT: u8 = 128;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParticleLevel {
    #[default]
    All,
    Decreased,
    Minimal,
}

impl ParticleLevel {
    pub const ALL: [Self; 3] = [Self::All, Self::Decreased, Self::Minimal];

    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::All => 0,
            Self::Decreased => 1,
            Self::Minimal => 2,
        }
    }

    #[must_use]
    pub const fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Decreased,
            2 => Self::Minimal,
            _ => Self::All,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttackIndicatorMode {
    Off,
    #[default]
    Crosshair,
    Hotbar,
}

impl AttackIndicatorMode {
    pub const ALL: [Self; 3] = [Self::Off, Self::Crosshair, Self::Hotbar];

    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Off => 0,
            Self::Crosshair => 1,
            Self::Hotbar => 2,
        }
    }

    #[must_use]
    pub const fn from_index(index: usize) -> Self {
        match index {
            0 => Self::Off,
            2 => Self::Hotbar,
            _ => Self::Crosshair,
        }
    }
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
    pub simulation_distance: u8,
    pub menu_background_blur: u8,
    pub operator_items_tab: bool,
    pub view_bobbing: bool,
    pub entity_shadows: bool,
    pub particles: ParticleLevel,
    pub cloud_distance: u8,
    pub damage_tilt: f32,
    pub attack_indicator: AttackIndicatorMode,
    pub language: LanguageCode,
    pub sound_volumes: SoundVolumes,
    pub toggle_sneak: bool,
    pub toggle_sprint: bool,
    pub key_binds: KeyBinds,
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
            simulation_distance: SIMULATION_DISTANCE_DEFAULT,
            menu_background_blur: MENU_BACKGROUND_BLUR_DEFAULT,
            operator_items_tab: false,
            view_bobbing: true,
            entity_shadows: true,
            particles: ParticleLevel::All,
            cloud_distance: CLOUD_DISTANCE_DEFAULT,
            damage_tilt: 1.0,
            attack_indicator: AttackIndicatorMode::Crosshair,
            language: LanguageCode::EN_US,
            sound_volumes: SoundVolumes::default(),
            toggle_sneak: false,
            toggle_sprint: false,
            key_binds: KeyBinds::default(),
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
        if !CLOUD_DISTANCE_RANGE.contains(&self.cloud_distance) {
            return Err(OptionsError::CloudDistance(self.cloud_distance));
        }
        if !(0.0..=1.0).contains(&self.damage_tilt) {
            return Err(OptionsError::DamageTilt(self.damage_tilt));
        }
        if !self.language.is_valid() {
            return Err(OptionsError::Language(self.language));
        }
        for (category, volume) in self.sound_volumes.entries() {
            if !(0.0..=1.0).contains(&volume) {
                return Err(OptionsError::SoundVolume(category, volume));
            }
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
            simulation_distance,
            menu_background_blur,
            operator_items_tab,
            view_bobbing,
            entity_shadows,
            particles,
            cloud_distance,
            damage_tilt,
            attack_indicator,
            language,
            sound_volumes,
            toggle_sneak,
            toggle_sprint,
            key_binds,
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
        take_change(&mut self.view_bobbing, before.view_bobbing, view_bobbing);
        take_change(
            &mut self.entity_shadows,
            before.entity_shadows,
            entity_shadows,
        );
        take_change(&mut self.particles, before.particles, particles);
        take_change(
            &mut self.cloud_distance,
            before.cloud_distance,
            cloud_distance,
        );
        take_change(&mut self.damage_tilt, before.damage_tilt, damage_tilt);
        take_change(
            &mut self.attack_indicator,
            before.attack_indicator,
            attack_indicator,
        );
        take_change(&mut self.language, before.language, language);
        take_change(&mut self.sound_volumes, before.sound_volumes, sound_volumes);
        take_change(&mut self.toggle_sneak, before.toggle_sneak, toggle_sneak);
        take_change(&mut self.toggle_sprint, before.toggle_sprint, toggle_sprint);
        take_change(&mut self.key_binds, before.key_binds, key_binds);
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
    use crate::{BindKey, SoundCategory};

    fn assert_copy<T: Copy>() {}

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
        ];
        for (options, error) in out_of_range {
            assert_eq!(options.validate(), Err(error));
        }
        assert!(serde_json::from_str::<ClientOptions>(r#"{"fog": 1}"#).is_err());
    }

    #[test]
    fn client_options_deserializes_legacy_json_and_validates_new_ranges() {
        assert_copy::<ClientOptions>();

        let legacy = r#"{
            "fov": 85,
            "smooth_light": false,
            "clouds": true,
            "brightness": 0.75,
            "gui_scale": 2,
            "sensitivity": 0.4,
            "vsync": true,
            "fullscreen": false,
            "max_framerate": 140
        }"#;
        let options: ClientOptions = serde_json::from_str(legacy).unwrap();
        assert_eq!(options.validate(), Ok(()));
        assert!(options.view_bobbing);
        assert!(options.entity_shadows);
        assert_eq!(options.particles, ParticleLevel::All);
        assert_eq!(options.cloud_distance, 128);
        assert_eq!(options.damage_tilt, 1.0);
        assert_eq!(options.attack_indicator, AttackIndicatorMode::Crosshair);
        assert_eq!(options.language.as_str(), "en_us");
        assert_eq!(options.sound_volumes, SoundVolumes::default());
        assert!(!options.toggle_sneak);
        assert!(!options.toggle_sprint);
        assert_eq!(options.key_binds.forward, BindKey::KeyW);
        assert_eq!(options.key_binds.toggle_hud, BindKey::F1);

        let ru = LanguageCode::parse("ru_ru").unwrap();
        let mut edited = options;
        edited.language = ru;
        edited.sound_volumes.master = 0.5;
        edited.key_binds.jump = BindKey::KeyG;
        let json = serde_json::to_string(&edited).unwrap();
        assert!(json.contains("\"ru_ru\""));
        let round_tripped: ClientOptions = serde_json::from_str(&json).unwrap();
        assert_eq!(round_tripped, edited);

        let bad_cloud_low = ClientOptions {
            cloud_distance: 1,
            ..options
        };
        assert_eq!(
            bad_cloud_low.validate(),
            Err(OptionsError::CloudDistance(1))
        );

        let bad_cloud_high = ClientOptions {
            cloud_distance: 129,
            ..options
        };
        assert_eq!(
            bad_cloud_high.validate(),
            Err(OptionsError::CloudDistance(129))
        );

        let bad_tilt = ClientOptions {
            damage_tilt: 1.5,
            ..options
        };
        assert_eq!(bad_tilt.validate(), Err(OptionsError::DamageTilt(1.5)));

        let bad_lang: ClientOptions = serde_json::from_str(r#"{"language": "EN-US"}"#).unwrap();
        assert!(matches!(
            bad_lang.validate(),
            Err(OptionsError::Language(_))
        ));

        let empty_lang: ClientOptions = serde_json::from_str(r#"{"language": ""}"#).unwrap();
        assert!(matches!(
            empty_lang.validate(),
            Err(OptionsError::Language(_))
        ));
        assert!(
            serde_json::from_str::<ClientOptions>(r#"{"language": "aaaaaaaaaaaaaaaaa"}"#).is_err()
        );

        let mut bad_sound = options;
        bad_sound.sound_volumes.hostile = -0.1;
        assert_eq!(
            bad_sound.validate(),
            Err(OptionsError::SoundVolume(SoundCategory::Hostile, -0.1))
        );
    }
}
