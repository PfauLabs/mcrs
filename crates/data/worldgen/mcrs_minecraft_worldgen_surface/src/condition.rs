use mcrs_minecraft_noise::proto::HashableF64;

pub type CondId = u32;
pub type NoiseId = u32;
pub type BiomeMaskId = u32;
pub type RandomId = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Xz,
    Y,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Condition {
    StoneDepth {
        offset: i32,
        add_surface_depth: bool,
        secondary_depth_range: i32,
        ceiling: bool,
    },
    Water {
        offset: i32,
        surface_depth_multiplier: i32,
        add_stone_depth: bool,
    },
    YAbove {
        anchor: i32,
        surface_depth_multiplier: i32,
        add_stone_depth: bool,
    },
    Biome {
        set: BiomeMaskId,
    },
    NoiseThreshold {
        noise: NoiseId,
        min: HashableF64,
        max: HashableF64,
        is_3d: bool,
    },
    VerticalGradient {
        random: RandomId,
        true_at_and_below: i32,
        false_at_and_above: i32,
    },
    Steep,
    Hole,
    AbovePreliminarySurface,
    Not(CondId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledCondition {
    pub kind: Condition,
    pub scope: Scope,
}
