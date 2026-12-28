use alloc::vec::Vec;
use core::slice::Iter;

use bevy_ecs::entity::Entity;

#[derive(Debug, Default)]
pub struct DropStacks {
    held: Vec<Entity>,
    removed: Vec<Entity>,
}

impl DropStacks {
    pub fn push(&mut self, stack: Entity) {
        if !self.held.contains(&stack) {
            self.held.push(stack);
        }
    }

    pub fn retain(&mut self, mut keep: impl FnMut(Entity) -> bool) {
        let removed = &mut self.removed;
        self.held.retain(|&stack| {
            let kept = keep(stack);
            if !kept {
                removed.push(stack);
            }
            kept
        });
    }

    pub(crate) fn removed(&self) -> impl Iterator<Item = Entity> {
        self.removed
            .iter()
            .copied()
            .filter(|stack| !self.held.contains(stack))
    }
}

impl<'a> IntoIterator for &'a DropStacks {
    type Item = &'a Entity;
    type IntoIter = Iter<'a, Entity>;

    fn into_iter(self) -> Self::IntoIter {
        self.held.iter()
    }
}
