#[rustfmt::skip]
pub mod density_function_keys;
#[rustfmt::skip]
pub mod density_function_type_keys;
#[rustfmt::skip]
pub mod registry_keys;
mod args;
mod build;
mod constant_value;
mod density_function;
mod distance_metric;
mod noise_generator_settings;
mod noise_settings;
mod noise_value;
mod settings;
mod spline;
mod tiling;

pub use args::{
    BlendedNoiseArguments, ClampArguments, ConstantHolder, FindTopSurfaceArguments,
    GradientArguments, IntervalSelectArguments, MAX_BLENDED_NOISE_SCALE,
    MAX_SMEAR_SCALE_MULTIPLIER, MAX_SURFACE_LOWER_BOUND, MIN_BLENDED_NOISE_SCALE,
    MIN_SMEAR_SCALE_MULTIPLIER, MIN_SURFACE_LOWER_BOUND, PowFunctionArguments,
    RoundFunctionArguments, ScaleValue, SingleArgumentFunction, SmearScaleMultiplier,
    TwoArgumentFunction, UpscaleArguments, UpscaleAxis, UpscaleMode,
};
pub use build::Functions;
pub use constant_value::ConstantValue;
pub use density_function::{DensityFunctionHolder, Df, ProtoDensityFunction};
pub use distance_metric::DistanceMetric;
pub use noise_generator_settings::{
    Aquifers, CHUNK_SURFACE_LEVEL, CLIMATE_ROOTS, CONTINENTS, DEPTH, DebugFunction, EROSION,
    FINAL_DENSITY, NoiseGeneratorSettings, RIDGES, ROOT_NAMES, RouterFunctions, SpawnTargetPoint,
    TEMPERATURE, VEGETATION,
};
pub use noise_settings::NoiseSettings;
pub use noise_value::{MAX_REASONABLE_NOISE_VALUE, NoiseValue};
pub use settings::{Either, ValueRange};
pub use spline::{ProtoMultipoint, ProtoSpline, SplinePoints};
pub use tiling::Tiling;

mcrs_minecraft_registries::resolve_as_is!(DensityFunctionHolder, NoiseGeneratorSettings);
