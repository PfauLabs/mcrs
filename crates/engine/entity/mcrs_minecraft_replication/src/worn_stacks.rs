use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_stack_wire::WireStack;

#[derive(Clone, Debug, PartialEq)]
pub struct WornStacks([WireStack; EquipmentSlot::ALL.len()]);

impl Default for WornStacks {
    fn default() -> Self {
        Self([const { WireStack::EMPTY }; EquipmentSlot::ALL.len()])
    }
}

impl FromIterator<(EquipmentSlot, WireStack)> for WornStacks {
    fn from_iter<I: IntoIterator<Item = (EquipmentSlot, WireStack)>>(stacks: I) -> Self {
        let mut worn = Self::default();
        for (slot, stack) in stacks {
            if let Some(held) = worn.0.get_mut(slot as usize) {
                *held = stack;
            }
        }
        worn
    }
}

impl WornStacks {
    #[must_use]
    pub fn changed_from(&self, sent: &Self) -> Vec<(EquipmentSlot, WireStack)> {
        EquipmentSlot::ALL
            .into_iter()
            .zip(self.0.iter().zip(&sent.0))
            .filter(|(_, (stack, sent))| stack != sent)
            .map(|(slot, (stack, _))| (slot, stack.clone()))
            .collect()
    }
}
