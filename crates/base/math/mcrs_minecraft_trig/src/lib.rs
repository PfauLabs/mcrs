mod angle;
mod atan;
mod atan_table;
mod sine;
mod sine_table;

pub use angle::{alerp, radians_from_degrees, wrap_degrees, wrap_degrees_f64};
pub use atan::{atan2, inverse_sqrt_estimate};
pub use sine::Sine;
pub use sine_table::{SINE_TABLE_LEN, earlier_sine_table, sine_table};
