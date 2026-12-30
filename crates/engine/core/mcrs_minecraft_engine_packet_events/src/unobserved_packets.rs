use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;

use crate::received::Trigger;

const WORD: i32 = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PacketIds([u64; 2]);

impl PacketIds {
    pub(crate) fn insert(&mut self, id: i32) {
        if let Some((word, bit)) = Self::place(id)
            && let Some(word) = self.0.get_mut(word)
        {
            *word |= bit;
        }
    }

    pub fn contains(self, id: i32) -> bool {
        Self::place(id)
            .is_some_and(|(word, bit)| self.0.get(word).is_some_and(|word| word & bit != 0))
    }

    fn place(id: i32) -> Option<(usize, u64)> {
        let id = u8::try_from(id)
            .ok()
            .filter(|&id| i32::from(id) < 2 * WORD)?;
        Some((usize::from(id / 64), 1 << (id % 64)))
    }
}

#[derive(Resource, Debug, Default)]
pub struct UnobservedPackets {
    seen: Vec<(i32, Trigger)>,
    seen_ids: PacketIds,
    unobserved: PacketIds,
}

impl UnobservedPackets {
    pub fn note(&mut self, id: i32, trigger: Trigger) {
        if PacketIds::place(id).is_some() && !self.seen_ids.contains(id) {
            self.seen_ids.insert(id);
            self.seen.push((id, trigger));
        }
    }

    pub fn refresh(world: &mut World) -> PacketIds {
        let Some(packets) = world.get_resource::<Self>() else {
            return PacketIds::default();
        };
        let mut unobserved = PacketIds::default();
        for &(id, trigger) in &packets.seen {
            if !trigger.is_observed(world) {
                unobserved.insert(id);
            }
        }
        if let Some(mut packets) = world.get_resource_mut::<Self>() {
            packets.unobserved = unobserved;
        }
        unobserved
    }

    pub fn ids(&self) -> PacketIds {
        self.unobserved
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Received;
    use bevy_ecs::observer::On;
    use mcrs_minecraft_protocol::game::ServerboundKeepAlive;

    #[test]
    fn a_packet_is_unobserved_exactly_while_no_observer_watches_it() {
        const ID: i32 = 70;
        let mut unobserved = PacketIds::default();
        unobserved.insert(ID);
        let observed = PacketIds::default();

        let mut world = World::new();
        let mut packets = UnobservedPackets::default();
        packets.note(ID, Trigger::of::<ServerboundKeepAlive>());
        world.insert_resource(packets);
        let entity = world.spawn_empty().id();
        let alone = UnobservedPackets::refresh(&mut world);

        let global = world
            .add_observer(|_: On<Received<ServerboundKeepAlive>>| {})
            .id();
        let under_global = UnobservedPackets::refresh(&mut world);
        world.despawn(global);
        let after_global = UnobservedPackets::refresh(&mut world);

        world
            .entity_mut(entity)
            .observe(|_: On<Received<ServerboundKeepAlive>>| {});
        let under_entity = UnobservedPackets::refresh(&mut world);
        world.despawn(entity);
        let after_entity = UnobservedPackets::refresh(&mut world);

        assert_eq!(
            [
                alone,
                under_global,
                after_global,
                under_entity,
                after_entity
            ],
            [unobserved, observed, unobserved, observed, unobserved]
        );
    }
}
