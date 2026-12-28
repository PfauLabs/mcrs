use alloc::vec::Vec;
use core::slice::Iter;

use bevy_ecs::entity::Entity;

#[derive(Debug)]
pub struct DropStacks {
    held: Vec<Entity>,
    removed: Vec<Entity>,
}

impl DropStacks {
    pub fn push(&mut self, stack: Entity) {
        self.held.push(stack);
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

    pub fn clear(&mut self) {
        self.removed.append(&mut self.held);
    }

    pub(crate) fn removed(&self) -> impl Iterator<Item = Entity> {
        self.removed
            .iter()
            .copied()
            .filter(|stack| !self.held.contains(stack))
    }
}

impl FromIterator<Entity> for DropStacks {
    fn from_iter<T: IntoIterator<Item = Entity>>(stacks: T) -> Self {
        Self {
            held: stacks.into_iter().collect(),
            removed: Vec::new(),
        }
    }
}

impl<'a> IntoIterator for &'a DropStacks {
    type Item = &'a Entity;
    type IntoIter = Iter<'a, Entity>;

    fn into_iter(self) -> Self::IntoIter {
        self.held.iter()
    }
}
