use cranelift_codegen::settings::{self, Configurable};
use cranelift_jit::{JITBuilder, JITModule};

#[derive(Clone, Copy)]
pub enum OptLevel {
    None,
    Speed,
}

impl OptLevel {
    fn name(self) -> &'static str {
        match self {
            OptLevel::None => "none",
            OptLevel::Speed => "speed",
        }
    }
}

pub fn jit_module(opt_level: OptLevel) -> Option<JITModule> {
    let mut flags = settings::builder();
    flags.set("opt_level", opt_level.name()).ok()?;
    flags.set("enable_verifier", "false").ok()?;
    let isa = cranelift_native::builder()
        .ok()?
        .finish(settings::Flags::new(flags))
        .ok()?;
    let fused_multiply_add = isa
        .isa_flags()
        .iter()
        .find(|flag| flag.name == "has_fma")
        .is_none_or(|flag| flag.as_bool().unwrap_or(false));
    if !fused_multiply_add {
        return None;
    }
    Some(JITModule::new(JITBuilder::with_isa(
        isa,
        cranelift_module::default_libcall_names(),
    )))
}

pub struct JitCode<F> {
    module: Option<JITModule>,
    entry: F,
}

impl<F: Copy> JitCode<F> {
    pub fn new(module: JITModule, entry: F) -> Self {
        Self {
            module: Some(module),
            entry,
        }
    }

    pub fn entry(&self) -> F {
        self.entry
    }
}

impl<F> Drop for JitCode<F> {
    fn drop(&mut self) {
        if let Some(module) = self.module.take() {
            // SAFETY: safe code gets the code of a module only as a raw address. A call of that
            // code is an unsafe operation, and its author keeps this value alive for the call.
            unsafe { module.free_memory() };
        }
    }
}

// SAFETY: a shared reference reads only `entry`. The module, which is not `Sync`, is touched only
// by `drop`, which holds the value exclusively.
unsafe impl<F: Sync> Sync for JitCode<F> {}
