use bevy_ecs::entity::Entity;
use rustc_hash::FxHashMap;

#[derive(Clone, Copy)]
struct Links {
    ahead: Option<Entity>,
    behind: Option<Entity>,
}

#[derive(Default)]
pub(crate) struct Queue {
    links: FxHashMap<Entity, Links>,
    front: Option<Entity>,
    back: Option<Entity>,
}

impl Queue {
    pub(crate) fn len(&self) -> usize {
        self.links.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.links.is_empty()
    }

    pub(crate) fn push_back(&mut self, player: Entity) {
        self.remove(player);
        let ahead = self.back.replace(player);
        match ahead.and_then(|ahead| self.links.get_mut(&ahead)) {
            Some(ahead) => ahead.behind = Some(player),
            None => self.front = Some(player),
        }
        let links = Links {
            ahead,
            behind: None,
        };
        self.links.insert(player, links);
    }

    pub(crate) fn pop_front(&mut self) -> Option<Entity> {
        let player = self.front?;
        self.remove(player);
        Some(player)
    }

    pub(crate) fn pop_back(&mut self) -> Option<Entity> {
        let player = self.back?;
        self.remove(player);
        Some(player)
    }

    pub(crate) fn remove(&mut self, player: Entity) -> bool {
        let Some(Links { ahead, behind }) = self.links.remove(&player) else {
            return false;
        };
        match ahead.and_then(|ahead| self.links.get_mut(&ahead)) {
            Some(ahead) => ahead.behind = behind,
            None => self.front = behind,
        }
        match behind.and_then(|behind| self.links.get_mut(&behind)) {
            Some(behind) => behind.ahead = ahead,
            None => self.back = ahead,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use bevy_ecs::entity::Entity;

    use super::Queue;

    #[derive(Clone, Copy, Debug)]
    enum Step {
        Push(u32),
        Remove(u32),
        PopFront,
        PopBack,
    }

    #[test]
    fn a_queue_keeps_the_order_of_a_deque_through_removals() {
        use Step::{PopBack, PopFront, Push, Remove};

        let steps = [
            PopFront,
            PopBack,
            Push(1),
            Remove(1),
            Push(1),
            Push(2),
            Push(3),
            Push(4),
            Push(5),
            Remove(3),
            Remove(3),
            Remove(1),
            Remove(5),
            Push(3),
            PopFront,
            Push(2),
            PopBack,
            Push(6),
            PopFront,
            PopBack,
            PopFront,
        ];
        let player = |index| Entity::from_raw_u32(index).unwrap();
        let mut queue = Queue::default();
        let mut model = VecDeque::new();
        for step in steps {
            match step {
                Push(index) => {
                    queue.push_back(player(index));
                    model.retain(|&held| held != player(index));
                    model.push_back(player(index));
                }
                Remove(index) => {
                    let held = model.contains(&player(index));
                    model.retain(|&held| held != player(index));
                    assert_eq!(queue.remove(player(index)), held, "{step:?}");
                }
                PopFront => assert_eq!(queue.pop_front(), model.pop_front(), "{step:?}"),
                PopBack => assert_eq!(queue.pop_back(), model.pop_back(), "{step:?}"),
            }
            assert_eq!(queue.len(), model.len(), "{step:?}");
        }
    }
}
