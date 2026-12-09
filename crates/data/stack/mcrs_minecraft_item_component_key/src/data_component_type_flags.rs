use crate::data_component_type_keys::DataComponentType;

const TRANSIENT: &[DataComponentType] = &[
    DataComponentType::CreativeSlotLock,
    DataComponentType::AdditionalTradeCost,
    DataComponentType::MapPostProcessing,
];

const UNIT: &[DataComponentType] = &[
    DataComponentType::Unbreakable,
    DataComponentType::CreativeSlotLock,
    DataComponentType::IntangibleProjectile,
    DataComponentType::Glider,
    DataComponentType::Waxed,
];

const IGNORE_SWAP_ANIMATION: &[DataComponentType] = &[DataComponentType::Damage];

const NESTED: &[DataComponentType] = &[
    DataComponentType::CanPlaceOn,
    DataComponentType::CanBreak,
    DataComponentType::UseRemainder,
    DataComponentType::ChargedProjectiles,
    DataComponentType::BundleContents,
    DataComponentType::PotDecorations,
    DataComponentType::Container,
    DataComponentType::SulfurCubeContent,
    DataComponentType::Lock,
];

const NBT_WIRE: &[DataComponentType] = &[
    DataComponentType::CustomData,
    DataComponentType::IntangibleProjectile,
    DataComponentType::DispenseBehavior,
    DataComponentType::MapDecorations,
    DataComponentType::DebugStickState,
    DataComponentType::BucketEntityData,
    DataComponentType::Recipes,
    DataComponentType::Lock,
    DataComponentType::ContainerLoot,
];

const fn holds(set: &[DataComponentType], kind: DataComponentType) -> bool {
    let mut rest = set;
    while let [first, tail @ ..] = rest {
        if *first as u16 == kind as u16 {
            return true;
        }
        rest = tail;
    }
    false
}

impl DataComponentType {
    #[must_use]
    pub const fn is_persistent(self) -> bool {
        !holds(TRANSIENT, self)
    }

    #[must_use]
    pub const fn is_unit(self) -> bool {
        holds(UNIT, self)
    }

    #[must_use]
    pub const fn ignores_swap_animation(self) -> bool {
        holds(IGNORE_SWAP_ANIMATION, self)
    }

    #[must_use]
    pub const fn is_nested(self) -> bool {
        holds(NESTED, self)
    }

    #[must_use]
    pub const fn is_nbt_wire(self) -> bool {
        holds(NBT_WIRE, self)
    }
}
