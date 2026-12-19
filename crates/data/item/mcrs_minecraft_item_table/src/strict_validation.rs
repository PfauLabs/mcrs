use core::fmt;

use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_shape::Values;
use mcrs_minecraft_item_stack::Damage;
use mcrs_minecraft_item_stack::MaxDamage;
use mcrs_minecraft_item_stack::MaxStackSize;
use mcrs_minecraft_item_stack::Prototypes;
use mcrs_minecraft_item_stack::Unbreakable;

use crate::bundle_weight::component;
use crate::bundle_weight::contents_weight;
use crate::bundle_weight::held_stacks;
use crate::stack_with_table::StackWithTable;

const NESTED: [DataComponentType; 3] = [
    DataComponentType::Container,
    DataComponentType::BundleContents,
    DataComponentType::ChargedProjectiles,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrictError {
    DamageableAndStackable,
    Overstacked { count: u32, max: u8 },
    Broken { damage: i32, max: i32 },
    BundleWeightOutOfRange,
}

impl fmt::Display for StrictError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DamageableAndStackable => {
                f.write_str("Item cannot be both damageable and stackable")
            }
            Self::Overstacked { count, max } => write!(
                f,
                "Item stack with count of {count} was larger than maximum: {max}"
            ),
            Self::Broken { damage, max } => write!(
                f,
                "Item stack damage {damage} was equal to or greater than maximum: {max}"
            ),
            Self::BundleWeightOutOfRange => f.write_str("Excessive total bundle weight"),
        }
    }
}

impl core::error::Error for StrictError {}

pub fn validate_strict<P: Prototypes + ?Sized>(
    view: &StackWithTable<'_, P>,
) -> Result<(), StrictError> {
    let max_damage: Option<MaxDamage> = Holds::get(view);
    let max = max_stack_size(view);
    if max_damage.is_some() && max > 1 {
        return Err(StrictError::DamageableAndStackable);
    }
    for kind in NESTED {
        for stack in held_stacks(view, kind) {
            let count = u32::try_from(stack.count()).unwrap_or(0);
            let nested_max = StackWithTable::of_stored(stack, view.table())
                .map_or(0, |nested| max_stack_size(&nested));
            if count > u32::from(nested_max) {
                return Err(StrictError::Overstacked {
                    count,
                    max: nested_max,
                });
            }
        }
    }
    if view.count() > u32::from(max) {
        return Err(StrictError::Overstacked {
            count: view.count(),
            max,
        });
    }
    if let Some(MaxDamage(max_damage)) = max_damage {
        let damage: Option<Damage> = Holds::get(view);
        let unbreakable: Option<Unbreakable> = Holds::get(view);
        if let (Some(Damage(damage)), None) = (damage, unbreakable) {
            let damage = damage.clamp(0, max_damage.max(0));
            if damage >= max_damage {
                return Err(StrictError::Broken {
                    damage,
                    max: max_damage,
                });
            }
        }
    }
    let has_contents = Values::value(view, component(DataComponentType::BundleContents)).is_some();
    if has_contents && contents_weight(view).is_none() {
        return Err(StrictError::BundleWeightOutOfRange);
    }
    Ok(())
}

fn max_stack_size<P: Prototypes + ?Sized>(view: &StackWithTable<'_, P>) -> u8 {
    let max: Option<MaxStackSize> = Holds::get(view);
    MaxStackSize::capacity(max)
}
