use bevy_ecs::resource::Resource;
use mcrs_minecraft_entity_key::EntityId;

const FIRST_ID: u32 = 2;
const ID_STEP: u32 = 2;
const ID_END: u32 = 1 << 31;

#[derive(Resource, Debug)]
pub struct EntityIdCounter {
    next: u32,
}

impl Default for EntityIdCounter {
    fn default() -> Self {
        Self { next: FIRST_ID }
    }
}

impl EntityIdCounter {
    pub fn allocate(&mut self, is_live: impl Fn(EntityId) -> bool) -> EntityId {
        loop {
            let id = EntityId(self.next);
            self.next = match self.next.saturating_add(ID_STEP) {
                next if next < ID_END => next,
                _ => FIRST_ID,
            };
            if !is_live(id) {
                return id;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_counter_gives_even_ids_wraps_to_the_first_and_skips_live_ids() {
        const LAST: u32 = i32::MAX.cast_unsigned() - 1;
        let new = EntityIdCounter::default().next;
        let cases: [(&str, u32, &[u32], [u32; 3]); 4] = [
            ("a new counter", new, &[], [2, 4, 6]),
            ("the end of the range", LAST, &[], [LAST, 2, 4]),
            ("live ids", new, &[2, 4, 8], [6, 10, 12]),
            ("live ids at both ends", LAST, &[LAST, 2], [4, 6, 8]),
        ];
        for (name, next, live, expected) in cases {
            let mut counter = EntityIdCounter { next };
            let given = expected.map(|_| counter.allocate(|id| live.contains(&id.0)));
            assert_eq!(given, expected.map(EntityId), "{name}");
        }
    }
}
