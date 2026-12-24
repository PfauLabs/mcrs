use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_protocol::frame::MAX_FRAME_BODY;

#[derive(Clone, Debug, PartialEq)]
pub struct SeenStacks([WireStack; EquipmentSlot::ALL.len()]);

impl Default for SeenStacks {
    fn default() -> Self {
        Self([const { WireStack::EMPTY }; EquipmentSlot::ALL.len()])
    }
}

impl FromIterator<(EquipmentSlot, WireStack)> for SeenStacks {
    fn from_iter<I: IntoIterator<Item = (EquipmentSlot, WireStack)>>(stacks: I) -> Self {
        let mut seen = Self::default();
        for (slot, stack) in stacks {
            if let Some(held) = seen.0.get_mut(slot as usize) {
                *held = stack;
            }
        }
        seen
    }
}

impl SeenStacks {
    pub const MAX_STACK_BYTES: usize = MAX_FRAME_BODY / (2 * EquipmentSlot::ALL.len());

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
