#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FluidKind {
    Water,
    Lava,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BubbleColumnKind {
    Up,
    DragDown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct StateFluid {
    packed: u8,
}

const LEVEL_MASK: u8 = 0b0000_0111;
const SOURCE_BIT: u8 = 0b0000_1000;
const KIND_SHIFT: u8 = 4;
const KIND_MASK: u8 = 0b0000_0011;
const BUBBLE_SHIFT: u8 = 6;
const BUBBLE_MASK: u8 = 0b0000_0011;

impl StateFluid {
    pub const EMPTY: Self = Self { packed: 0 };

    #[must_use]
    pub const fn new(
        kind: FluidKind,
        level: u8,
        source: bool,
        bubble_column: Option<BubbleColumnKind>,
    ) -> Self {
        let clamped_level = if level < 1 {
            1
        } else if level > 8 {
            8
        } else {
            level
        };
        let kind_bits = match kind {
            FluidKind::Water => 1_u8,
            FluidKind::Lava => 2_u8,
        };
        let bubble_bits = match bubble_column {
            None => 0_u8,
            Some(BubbleColumnKind::Up) => 1_u8,
            Some(BubbleColumnKind::DragDown) => 2_u8,
        };
        let source_bit = if source { SOURCE_BIT } else { 0 };
        Self {
            packed: (clamped_level - 1)
                | source_bit
                | (kind_bits << KIND_SHIFT)
                | (bubble_bits << BUBBLE_SHIFT),
        }
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        ((self.packed >> KIND_SHIFT) & KIND_MASK) == 0
    }

    #[must_use]
    pub const fn kind(self) -> Option<FluidKind> {
        match (self.packed >> KIND_SHIFT) & KIND_MASK {
            1 => Some(FluidKind::Water),
            2 => Some(FluidKind::Lava),
            _ => None,
        }
    }

    #[must_use]
    pub const fn level(self) -> u8 {
        if self.is_empty() {
            0
        } else {
            (self.packed & LEVEL_MASK) + 1
        }
    }

    #[must_use]
    pub const fn is_source(self) -> bool {
        !self.is_empty() && (self.packed & SOURCE_BIT) != 0
    }

    #[must_use]
    pub const fn bubble_column(self) -> Option<BubbleColumnKind> {
        match (self.packed >> BUBBLE_SHIFT) & BUBBLE_MASK {
            1 => Some(BubbleColumnKind::Up),
            2 => Some(BubbleColumnKind::DragDown),
            _ => None,
        }
    }

    #[must_use]
    pub fn own_height(self) -> f32 {
        if self.is_empty() {
            0.0
        } else {
            own_surface_height(self.level())
        }
    }
}

#[must_use]
pub fn own_surface_height(level: u8) -> f32 {
    f32::from(level.clamp(1, 8)) / 9.0
}
