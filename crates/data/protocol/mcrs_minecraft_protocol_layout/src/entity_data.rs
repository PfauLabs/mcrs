#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdValue {
    Stack,
    Profile,
    BlockState,
    OptionalBlockState,
    Particle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityDataValue {
    Bool,
    Fixed(usize),
    OptionalFixed(usize),
    VarInt,
    VarInts(usize),
    VarLong,
    String,
    Text,
    OptionalText,
    Particles,
    OptionalGlobalPos,
    Id(IdValue),
}

#[derive(Clone, Copy, Debug)]
pub struct EntityDataTable {
    values: &'static [EntityDataValue],
}

impl EntityDataTable {
    #[must_use]
    pub const fn new(values: &'static [EntityDataValue]) -> Self {
        Self { values }
    }

    #[must_use]
    pub fn value(&self, serializer: i32) -> Option<EntityDataValue> {
        usize::try_from(serializer)
            .ok()
            .and_then(|index| self.values.get(index))
            .copied()
    }
}
