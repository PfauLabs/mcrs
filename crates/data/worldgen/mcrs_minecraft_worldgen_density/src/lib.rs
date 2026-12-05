#[cfg(feature = "jit")]
mod block_jit;
pub mod bounds;
mod branch;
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
mod cell_kernel;
#[cfg(feature = "jit")]
mod cell_lowering;
#[cfg(feature = "jit")]
mod cell_plan;
pub mod density_node;
pub mod distance;
pub mod end_island;
pub mod gradient;
#[cfg(feature = "jit")]
mod jit_code;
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
#[cfg(feature = "jit")]
mod octave_kernel;
#[cfg(feature = "jit")]
mod pointwise;
pub mod program;
pub mod program_shape_error;
#[cfg(feature = "jit")]
mod skip_guard;
pub mod spline;
mod top_surface_inputs;
mod window;
#[cfg(feature = "jit")]
mod y_octave_table;

#[cfg(feature = "jit")]
pub use block_jit::BlockJit;
#[cfg(feature = "jit")]
pub use cell_geometry::CellGeometry;
#[cfg(feature = "jit")]
pub use cell_jit::CellJit;
#[cfg(feature = "jit")]
pub use jit_scratch::JitScratch;

pub const FAST_PROFILE: bool = cfg!(feature = "fast");
