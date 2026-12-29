use core::slice::Iter;

use bevy_ecs::entity::Entity;
use smallvec::SmallVec;

#[derive(Debug)]
pub struct DropStacks {
    held: SmallVec<[Entity; 1]>,
    removed: SmallVec<[Entity; 1]>,
}

impl DropStacks {
    pub(crate) fn new(stacks: SmallVec<[Entity; 1]>) -> Self {
        let mut list = Self {
            held: SmallVec::new(),
            removed: SmallVec::new(),
        };
        for stack in stacks {
            list.push(stack);
        }
        list
    }

    pub fn push(&mut self, stack: Entity) {
        if !self.held.contains(&stack) {
            self.held.push(stack);
        }
    }

    pub fn retain(&mut self, mut keep: impl FnMut(Entity) -> bool) {
        let removed = &mut self.removed;
        self.held.retain(|&mut stack| {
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
