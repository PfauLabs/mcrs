const BLOCKS_PER_CHUNK: f32 = 16.0;
const SUNRISE_MIN_RENDER_DISTANCE: u8 = 4;
const RAIN_DARKNESS: [f32; 3] = [0.5, 0.5, 0.4];
const THUNDER_DARKNESS: f32 = 0.5;
const SKY_TERM_CHUNKS: f32 = 32.0;
const SKY_TERM_LOW_END: f32 = 0.25;
const SKY_TERM_EXPONENT: f64 = 0.25;
const MAX_ENVIRONMENTAL_FOG_END: f32 = 512.0;
const DEFAULT_WATER_FOG_COLOR: [f32; 3] = [5.0 / 255.0, 5.0 / 255.0, 51.0 / 255.0];
const LAVA_FOG_COLOR: [f32; 3] = [153.0 / 255.0, 25.0 / 255.0, 0.0];
const POWDER_SNOW_FOG_COLOR: [f32; 3] = [159.0 / 255.0, 187.0 / 255.0, 204.0 / 255.0];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CameraMedium {
    #[default]
    Air,
    Water,
    Lava,
    PowderSnow,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CameraSubject {
    #[default]
    LocalPlayer,
    OtherEntity,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RainFog(f32);

impl RainFog {
    #[must_use]
    pub const fn new() -> Self {
        Self(0.0)
    }

    #[must_use]
    pub const fn factor(self) -> f32 {
        self.0
    }

    pub fn step(&mut self, rain: f32, sky_light: u8, precipitation: bool, dt_ticks: f32) -> f32 {
        let sky = ((f32::from(sky_light.min(15)) - 8.0) / 7.0).clamp(0.0, 1.0);
        let biome = if precipitation { 1.0 } else { 0.5 };
        let target = rain * sky * biome;
        self.0 += (target - self.0) * (0.2 * dt_ticks).clamp(0.0, 1.0);
        if target == 0.0 && self.0 < 1e-4 {
            self.0 = 0.0;
        }
        self.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UnderwaterVision(u16);

impl UnderwaterVision {
    #[must_use]
    pub const fn new() -> Self {
        Self(0)
    }

    #[must_use]
    pub const fn with_timer(timer: u16) -> Self {
        Self(if timer > 600 { 600 } else { timer })
    }

    #[must_use]
    pub const fn timer(self) -> u16 {
        self.0
    }

    pub fn tick(&mut self, eye_in_water: bool, spectator: bool) {
        if eye_in_water {
            self.0 = self
                .0
                .saturating_add(if spectator { 10 } else { 1 })
                .min(600);
        } else {
            self.0 = self.0.saturating_sub(10);
        }
    }

    #[must_use]
    pub fn factor(self, eye_in_water: bool) -> f32 {
        if !eye_in_water {
            return 0.0;
        }
        if self.0 >= 600 {
            return 1.0;
        }
        let ticks = f32::from(self.0);
        let a = (ticks / 100.0).clamp(0.0, 1.0);
        let b = if self.0 < 100 {
            0.0
        } else {
            ((ticks - 100.0) / 500.0).clamp(0.0, 1.0)
        };
        a * 0.6 + b * (1.0 - 0.6)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FogInputs {
    pub medium: CameraMedium,
    pub camera_subject: CameraSubject,
    pub spectator: bool,
    pub fire_resistance: bool,
    pub fog_color: [f32; 3],
    pub sky_color: [f32; 3],
    pub sunrise_color: [f32; 3],
    pub sunrise_alpha: f32,
    pub sun_angle: f32,
    pub fog_start_distance: f32,
    pub fog_end_distance: f32,
    pub sky_fog_end_distance: f32,
    pub cloud_fog_end_distance: f32,
    pub water_fog_color: [f32; 3],
    pub water_fog_start_distance: f32,
    pub water_fog_end_distance: f32,
    pub underwater_vision: f32,
    pub render_distance: u8,
    pub cloud_distance: u8,
    pub view_east: f32,
    pub rain_level: f32,
    pub thunder_level: f32,
    pub rain_fog_factor: f32,
    pub camera_y: f32,
    pub min_y: f32,
    pub flat: bool,
}

impl Default for FogInputs {
    fn default() -> Self {
        Self {
            medium: CameraMedium::Air,
            camera_subject: CameraSubject::LocalPlayer,
            spectator: false,
            fire_resistance: false,
            fog_color: [0.0; 3],
            sky_color: [0.0; 3],
            sunrise_color: [0.0; 3],
            sunrise_alpha: 0.0,
            sun_angle: 0.0,
            fog_start_distance: 0.0,
            fog_end_distance: 0.0,
            sky_fog_end_distance: 0.0,
            cloud_fog_end_distance: 0.0,
            water_fog_color: DEFAULT_WATER_FOG_COLOR,
            water_fog_start_distance: -8.0,
            water_fog_end_distance: 96.0,
            underwater_vision: 0.0,
            render_distance: 0,
            cloud_distance: 0,
            view_east: 0.0,
            rain_level: 0.0,
            thunder_level: 0.0,
            rain_fog_factor: 0.0,
            camera_y: 0.0,
            min_y: f32::NEG_INFINITY,
            flat: false,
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
        let render_end = BLOCKS_PER_CHUNK * f32::from(inputs.render_distance);
        let render_length = (render_end / 10.0).clamp(4.0, 64.0);
        let render_distance = FogRamp {
            start: render_end - render_length,
            end: render_end,
        };
        let (color, environmental, sky_end, cloud_end) = match inputs.medium {
            CameraMedium::Lava => {
                let ramp = liquid_ramp(inputs, CameraMedium::Lava);
                (LAVA_FOG_COLOR, ramp, ramp.end, ramp.end)
            }
            CameraMedium::PowderSnow => {
                let ramp = liquid_ramp(inputs, CameraMedium::PowderSnow);
                (POWDER_SNOW_FOG_COLOR, ramp, ramp.end, ramp.end)
            }
            CameraMedium::Water => {
                let scale = match inputs.camera_subject {
                    CameraSubject::LocalPlayer => inputs.underwater_vision.max(0.25),
                    CameraSubject::OtherEntity => 1.0,
                };
                let ramp = FogRamp {
                    start: inputs.water_fog_start_distance,
                    end: inputs.water_fog_end_distance * scale,
                };
                (water_color(inputs), ramp, ramp.end, ramp.end)
            }
            CameraMedium::Air => {
                let color = void_darkness(air_color(inputs), inputs);
                let q = inputs.rain_fog_factor;
                let env = if inputs.fog_end_distance > MAX_ENVIRONMENTAL_FOG_END && q <= 0.0 {
                    FogRamp::NONE
                } else {
                    let raw_es = inputs.fog_start_distance - 160.0 * q;
                    let start = if inputs.fog_end_distance > MAX_ENVIRONMENTAL_FOG_END && q < 1.0 {
                        inputs.fog_end_distance + (raw_es - inputs.fog_end_distance) * q
                    } else {
                        raw_es
                    };
                    let end = (inputs.fog_end_distance - 256.0 * q)
                        .max(inputs.fog_end_distance.min(96.0));
                    FogRamp { start, end }
                };
                let cloud_end = BLOCKS_PER_CHUNK * f32::from(inputs.cloud_distance);
                (
                    color,
                    env,
                    render_end.min(inputs.sky_fog_end_distance),
                    cloud_end.min(inputs.cloud_fog_end_distance),
                )
            }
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
pub fn ramp(distance: f32, start: f32, end: f32) -> f32 {
    if distance <= start {
        0.0
    } else if distance >= end {
        1.0
    } else {
        (distance - start) / (end - start)
    }
}

#[must_use]
pub fn fog_value(ds: f32, dc: f32, env: FogRamp, render: FogRamp) -> f32 {
    ramp(ds, env.start, env.end).max(ramp(dc, render.start, render.end))
}

fn liquid_ramp(inputs: &FogInputs, medium: CameraMedium) -> FogRamp {
    if inputs.spectator {
        return FogRamp {
            start: -8.0,
            end: 8.0 * f32::from(inputs.render_distance),
        };
    }
    match medium {
        CameraMedium::Lava if inputs.fire_resistance => FogRamp {
            start: 0.0,
            end: 5.0,
        },
        CameraMedium::Lava => FogRamp {
            start: 0.25,
            end: 1.0,
        },
        _ => FogRamp {
            start: 0.0,
            end: 2.0,
        },
    }
}

fn void_darkness(color: [f32; 3], inputs: &FogInputs) -> [f32; 3] {
    let onset = if inputs.flat { 1.0 } else { 32.0 };
    let amount = ((onset + inputs.min_y - inputs.camera_y) / onset).clamp(0.0, 1.0);
    if amount > 0.0 {
        let factor = (1.0 - amount) * (1.0 - amount);
        color.map(|c| c * factor)
    } else {
        color
    }
}

fn water_color(inputs: &FogInputs) -> [f32; 3] {
    let rgb = void_darkness(inputs.water_fog_color, inputs);
    let brighten = match inputs.camera_subject {
        CameraSubject::LocalPlayer => inputs.underwater_vision,
        CameraSubject::OtherEntity => 1.0,
    };
    let max = rgb[0].max(rgb[1]).max(rgb[2]);
    if max > 0.0 {
        let scale = 1.0 / max;
        rgb.map(|c| c + brighten * (c * scale - c))
    } else {
        rgb
    }
}

fn air_color(inputs: &FogInputs) -> [f32; 3] {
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
        sky = darken(sky, RAIN_DARKNESS.map(|d| 1.0 - d * inputs.rain_level));
    }
    if inputs.thunder_level > 0.0 {
        sky = darken(sky, [1.0 - THUNDER_DARKNESS * inputs.thunder_level; 3]);
    }
    let chunks =
        (inputs.sky_fog_end_distance / BLOCKS_PER_CHUNK).min(f32::from(inputs.render_distance));
    let progress = (chunks / SKY_TERM_CHUNKS).clamp(0.0, 1.0);
    let base = SKY_TERM_LOW_END + progress * (1.0 - SKY_TERM_LOW_END);
    lerp(
        1.0 - libm::pow(f64::from(base), SKY_TERM_EXPONENT) as f32,
        color,
        sky,
    )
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
