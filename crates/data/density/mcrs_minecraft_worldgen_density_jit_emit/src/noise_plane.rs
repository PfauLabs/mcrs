use cranelift_codegen::ir::Value;

#[derive(Clone, Copy)]
pub(crate) struct PlaneKey {
    pub(crate) perms: Value,
    pub(crate) gradients: Value,
    pub(crate) x_low: Value,
    pub(crate) x_high: Value,
    pub(crate) z_section: Value,
}

#[derive(Clone, Copy)]
pub(crate) struct Plane {
    pub(crate) at: Value,
    pub(crate) slope: Value,
}

#[derive(Clone, Copy)]
pub(crate) struct Carry {
    pub(crate) section: Value,
    pub(crate) lower: Plane,
    pub(crate) upper: Plane,
}
