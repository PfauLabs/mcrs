use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_shape::Values;

use crate::Damage;
use crate::MaxDamage;
use crate::Unbreakable;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Durability {
    damage: i32,
    max: i32,
}

impl Durability {
    #[must_use]
    pub fn of<H: Values>(holder: &H) -> Option<Self> {
        let unbreakable: Option<Unbreakable> = holder.get();
        if unbreakable.is_some() {
            return None;
        }
        let MaxDamage(max) = holder.get()?;
        let Damage(damage) = holder.get()?;
        let max = max.max(0);
        Some(Self {
            damage: damage.clamp(0, max),
            max,
        })
    }

    #[must_use]
    pub const fn damage(self) -> i32 {
        self.damage
    }

    #[must_use]
    pub const fn max(self) -> i32 {
        self.max
    }

    #[must_use]
    pub const fn is_broken(self) -> bool {
        self.damage >= self.max
    }

    #[must_use]
    pub fn damaged_by(self, amount: i32) -> Self {
        Self {
            damage: self.damage.saturating_add(amount).clamp(0, self.max),
            max: self.max,
        }
    }
}
