#[rustfmt::skip]
pub mod density_function_keys;
#[rustfmt::skip]
pub mod density_function_type_keys;
#[rustfmt::skip]
pub mod registry_keys;
pub mod aquifer;
pub mod aquifer_cells;
pub mod aquifer_config;
pub mod aquifer_memory;
pub mod beta;
#[cfg(feature = "jit")]
mod block_jit;
pub mod bounds;
mod branch;
pub mod cell;
#[cfg(feature = "jit")]
mod cell_emitter;
#[cfg(feature = "jit")]
mod cell_frame;
#[cfg(feature = "jit")]
mod cell_geometry;
#[cfg(feature = "jit")]
mod cell_group;
mod cell_interpolation;
#[cfg(feature = "jit")]
mod cell_jit;
#[cfg(feature = "jit")]
mod cell_lowering;
#[cfg(feature = "jit")]
mod cell_plan;
pub mod column_bound;
pub mod column_seeds;
pub mod compile;
pub mod density_node;
pub mod distance;
pub mod end_island;
pub mod fluid_status;
pub mod global_fluid;
pub mod gradient;
mod interval_memo;
#[cfg(feature = "jit")]
mod jit_code;
#[cfg(feature = "jit")]
mod jit_kernels;
#[cfg(feature = "jit")]
mod jit_scratch;
#[cfg(feature = "jit")]
mod lane_emitter;
mod lattice;
#[cfg(feature = "jit")]
mod node_graph;
pub mod noise_node;
#[cfg(feature = "jit")]
mod noise_plane;
pub mod noise_settings;
#[cfg(feature = "jit")]
mod octave_kernel;
#[cfg(feature = "jit")]
mod pointwise;
pub mod program;
pub mod program_shape_error;
pub mod proto;
pub mod router;
pub mod router_key;
pub mod row_count_error;
#[cfg(feature = "jit")]
mod skip_guard;
pub mod spline;
mod top_surface_inputs;
mod window;
#[cfg(feature = "jit")]
mod y_octave_table;

#[cfg(feature = "jit")]
pub use jit_kernels::JitKernels;

pub const FAST_PROFILE: bool = cfg!(feature = "fast");

mcrs_minecraft_registries::resolve_as_is!(
    crate::proto::DensityFunctionHolder,
    crate::router::NoiseGeneratorSettings
);
