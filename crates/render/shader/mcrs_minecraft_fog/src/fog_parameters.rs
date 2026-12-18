const BLOCKS_PER_CHUNK: f32 = 16.0;
const SUNRISE_MIN_RENDER_DISTANCE: u8 = 4;
const RAIN_DARKNESS: [f32; 3] = [0.5, 0.5, 0.4];
const THUNDER_DARKNESS: f32 = 0.5;
const SKY_TERM_CHUNKS: f32 = 32.0;
const SKY_TERM_LOW_END: f32 = 0.25;
const SKY_TERM_EXPONENT: f64 = 0.25;
const MAX_ENVIRONMENTAL_FOG_END: f32 = 512.0;
const RAIN_ENV_START_OFFSET: f32 = 160.0;
const RAIN_ENV_END_OFFSET: f32 = 256.0;
const RAIN_ENV_MIN_END: f32 = 96.0;
const RAIN_FOG_RATE_PER_TICK: f32 = 0.2;
const RAIN_FOG_MIN_SKY_LIGHT: f32 = 8.0;
const RAIN_FOG_SKY_LIGHT_SPAN: f32 = 7.0;
const DRY_BIOME_RAIN_FOG_FACTOR: f32 = 0.5;

const DEFAULT_WATER_FOG_COLOR: [f32; 3] = [5.0 / 255.0, 5.0 / 255.0, 51.0 / 255.0];
const DEFAULT_WATER_FOG_START: f32 = -8.0;
const DEFAULT_WATER_FOG_END: f32 = 96.0;

const LAVA_FOG_COLOR: [f32; 3] = [0.6, 0.1, 0.0];
const LAVA_FOG_START: f32 = 0.25;
const LAVA_FOG_END: f32 = 1.0;

const POWDER_SNOW_FOG_COLOR: [f32; 3] = [0.623, 0.734, 0.785];
const POWDER_SNOW_FOG_START: f32 = 0.0;
const POWDER_SNOW_FOG_END: f32 = 2.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CameraMedium {
    #[default]
    Air,
    Water,
    Lava,
    PowderSnow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FogInputs {
    pub fog_color: [f32; 3],
    pub sky_color: [f32; 3],
    pub sunrise_color: [f32; 3],
    pub sunrise_alpha: f32,
    pub sun_angle: f32,
    pub fog_start_distance: f32,
    pub fog_end_distance: f32,
    pub sky_fog_end_distance: f32,
    pub cloud_fog_end_distance: f32,
    pub render_distance: u8,
    pub cloud_distance: u8,
    pub view_east: f32,
    pub rain_level: f32,
    pub thunder_level: f32,
    pub water_fog_color: [f32; 3],
    pub water_fog_start_distance: f32,
    pub water_fog_end_distance: f32,
    pub rain_fog_factor: f32,
}

impl Default for FogInputs {
    fn default() -> Self {
        Self {
            fog_color: [0.0; 3],
            sky_color: [0.0; 3],
            sunrise_color: [0.0; 3],
            sunrise_alpha: 0.0,
            sun_angle: 0.0,
            fog_start_distance: 0.0,
            fog_end_distance: 0.0,
            sky_fog_end_distance: 0.0,
            cloud_fog_end_distance: 0.0,
            render_distance: 0,
            cloud_distance: 0,
            view_east: 0.0,
            rain_level: 0.0,
            thunder_level: 0.0,
            water_fog_color: DEFAULT_WATER_FOG_COLOR,
            water_fog_start_distance: DEFAULT_WATER_FOG_START,
            water_fog_end_distance: DEFAULT_WATER_FOG_END,
            rain_fog_factor: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FogRamp {
    pub start: f32,
    pub end: f32,
}

impl FogRamp {
    pub const NONE: Self = Self {
        start: f32::MAX,
        end: f32::MAX,
    };
}

#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FogParameters {
    pub color: [f32; 3],
    pub environmental: FogRamp,
    pub render_distance: FogRamp,
    pub sky_end: f32,
    pub cloud_end: f32,
}

impl FogParameters {
    #[must_use]
    pub fn from_inputs(inputs: &FogInputs) -> Self {
        Self::from_inputs_for_medium(inputs, CameraMedium::Air)
    }

    #[must_use]
    pub fn from_inputs_for_medium(inputs: &FogInputs, medium: CameraMedium) -> Self {
        let render_end = BLOCKS_PER_CHUNK * f32::from(inputs.render_distance);
        let render_length = (render_end / 10.0).clamp(4.0, 64.0);
        let cloud_end = BLOCKS_PER_CHUNK * f32::from(inputs.cloud_distance);
        let render_distance = FogRamp {
            start: render_end - render_length,
            end: render_end,
        };
        let sky_end = render_end.min(inputs.sky_fog_end_distance);
        let cloud_end = cloud_end.min(inputs.cloud_fog_end_distance);

        let (color, environmental) = match medium {
            CameraMedium::Air => (color(inputs), air_environmental(inputs)),
            CameraMedium::Water => (
                inputs.water_fog_color,
                FogRamp {
                    start: inputs.water_fog_start_distance,
                    end: inputs.water_fog_end_distance,
                },
            ),
            CameraMedium::Lava => (
                LAVA_FOG_COLOR,
                FogRamp {
                    start: LAVA_FOG_START,
                    end: LAVA_FOG_END,
                },
            ),
            CameraMedium::PowderSnow => (
                POWDER_SNOW_FOG_COLOR,
                FogRamp {
                    start: POWDER_SNOW_FOG_START,
                    end: POWDER_SNOW_FOG_END,
                },
            ),
        };

        Self {
            color,
            environmental,
            render_distance,
            sky_end,
            cloud_end,
        }
    }
}

#[must_use]
pub fn step_rain_fog_factor(
    current: f32,
    rain_level: f32,
    sky_light: u8,
    has_precipitation: bool,
    delta_ticks: f32,
) -> f32 {
    let sky =
        ((f32::from(sky_light) - RAIN_FOG_MIN_SKY_LIGHT) / RAIN_FOG_SKY_LIGHT_SPAN).clamp(0.0, 1.0);
    let biome = if has_precipitation {
        1.0
    } else {
        DRY_BIOME_RAIN_FOG_FACTOR
    };
    let rain = if rain_level.is_finite() {
        rain_level.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let target = rain * sky * biome;
    let delta = if delta_ticks.is_finite() {
        delta_ticks.max(0.0)
    } else {
        0.0
    };
    let factor = (RAIN_FOG_RATE_PER_TICK * delta).min(1.0);
    let base = if current.is_finite() { current } else { 0.0 };
    base + (target - base) * factor
}

fn air_environmental(inputs: &FogInputs) -> FogRamp {
    let rain_fog = if inputs.rain_fog_factor.is_finite() {
        inputs.rain_fog_factor.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if rain_fog <= 0.0 && inputs.fog_end_distance > MAX_ENVIRONMENTAL_FOG_END {
        return FogRamp::NONE;
    }
    let start = inputs.fog_start_distance - RAIN_ENV_START_OFFSET * rain_fog;
    let end = inputs
        .fog_end_distance
        .min(RAIN_ENV_MIN_END)
        .max(inputs.fog_end_distance - RAIN_ENV_END_OFFSET * rain_fog);
    FogRamp { start, end }
}

fn color(inputs: &FogInputs) -> [f32; 3] {
    let mut color = inputs.fog_color;
    if inputs.render_distance >= SUNRISE_MIN_RENDER_DISTANCE {
        let sun_east: f32 = if libm::sinf(inputs.sun_angle.to_radians()) > 0.0 {
            -1.0
        } else {
            1.0
        };
        let toward_sun = sun_east * inputs.view_east;
        if toward_sun > 0.0 && inputs.sunrise_alpha > 0.0 {
            color = lerp(
                toward_sun * inputs.sunrise_alpha,
                color,
                inputs.sunrise_color,
            );
        }
    }

    let mut sky = inputs.sky_color;
    if inputs.rain_level > 0.0 {
        sky = darken(
            sky,
            RAIN_DARKNESS.map(|darkness| 1.0 - darkness * inputs.rain_level),
        );
    }
    if inputs.thunder_level > 0.0 {
        sky = darken(sky, [1.0 - THUNDER_DARKNESS * inputs.thunder_level; 3]);
    }

    let chunks =
        (inputs.sky_fog_end_distance / BLOCKS_PER_CHUNK).min(f32::from(inputs.render_distance));
    let progress = (chunks / SKY_TERM_CHUNKS).clamp(0.0, 1.0);
    let base = SKY_TERM_LOW_END + progress * (1.0 - SKY_TERM_LOW_END);
    let sky_share = 1.0 - libm::pow(f64::from(base), SKY_TERM_EXPONENT) as f32;
    lerp(sky_share, color, sky)
}

fn lerp(amount: f32, from: [f32; 3], to: [f32; 3]) -> [f32; 3] {
    let mut color = from;
    for (channel, target) in color.iter_mut().zip(to) {
        *channel += amount * (target - *channel);
    }
    color
}

fn darken(color: [f32; 3], factors: [f32; 3]) -> [f32; 3] {
    let mut darker = color;
    for (channel, factor) in darker.iter_mut().zip(factors) {
        *channel = (*channel * factor).clamp(0.0, 1.0);
    }
    darker
}
