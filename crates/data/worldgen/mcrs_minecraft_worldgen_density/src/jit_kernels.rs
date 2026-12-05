#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct JitKernels {
    pub cell_inputs: bool,
    pub final_density: bool,
}
