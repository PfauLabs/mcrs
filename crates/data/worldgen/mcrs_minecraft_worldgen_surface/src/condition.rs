use mcrs_minecraft_noise::proto::HashableF64;

pub(crate) type CondId = u32;
pub(crate) type NoiseId = u32;
pub(crate) type BiomeMaskId = u32;
pub type RandomId = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    Xz,
    Y,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum NoiseDims {
    Planar,
    Volumetric,
}

impl NoiseDims {
    pub(crate) fn of_flag(is_3d: bool) -> Self {
        if is_3d {
            Self::Volumetric
        } else {
            Self::Planar
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Condition {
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
        dims: NoiseDims,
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
pub(crate) struct CompiledCondition {
    pub kind: Condition,
    pub scope: Scope,
}
