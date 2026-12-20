#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleOptions {
    BlockState,
    Stack,
    Fixed(usize),
    VarInt,
    Vibration,
    Trail,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParticleForm {
    pub id: u32,
    pub options: ParticleOptions,
}

#[derive(Clone, Copy, Debug)]
pub struct ParticleTable {
    forms: &'static [ParticleForm],
}

impl ParticleTable {
    #[must_use]
    pub const fn new(forms: &'static [ParticleForm]) -> Self {
        Self { forms }
    }

    #[must_use]
    pub fn options(&self, id: u32) -> Option<ParticleOptions> {
        self.forms
            .iter()
            .find(|form| form.id == id)
            .map(|form| form.options)
    }
}

include!("../generated/particles.rs");
