use std::mem;

use bevy_app::{App, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::{Local, Res, ResMut};
use rustc_hash::FxHashMap;

use mcrs_minecraft_engine_bus::ColumnRequest;
use mcrs_minecraft_engine_cells::{TickDimensions, TickDimensionsSet};
use mcrs_minecraft_engine_channel::{DimClosed, DimOpened, RoutedInput, ToDim};
use mcrs_minecraft_engine_packet_events::PacketIds;
use mcrs_minecraft_engine_shared::InboundPlayerPacket;
use mcrs_minecraft_network::Instant;
use mcrs_minecraft_numeric::clear_scratch_to_peak;

#[derive(Resource, Default)]
pub struct DimInputs(FxHashMap<Entity, Pending>);

struct Pending {
    input: RoutedInput,
    unobserved: PacketIds,
}

impl DimInputs {
    pub fn insert(&mut self, dim: Entity) {
        self.0.entry(dim).or_insert_with(|| Pending {
            input: RoutedInput::new(dim),
            unobserved: PacketIds::default(),
        });
    }

    pub fn remove(&mut self, dim: Entity) {
        self.0.remove(&dim);
    }

    #[must_use]
    pub fn send_control(&mut self, dim: Entity, message: ToDim) -> bool {
        let Some(pending) = self.0.get_mut(&dim) else {
            return false;
        };
        pending.input.control.push(message);
        true
    }

    pub fn send_serverbound(&mut self, dim: Entity, packet: InboundPlayerPacket) {
        if let Some(pending) = self.0.get_mut(&dim) {
            pending.input.serverbound.push(packet);
        }
    }

    pub fn send_column_requests(
        &mut self,
        dim: Entity,
        requests: impl IntoIterator<Item = ColumnRequest>,
    ) {
        if let Some(pending) = self.0.get_mut(&dim) {
            pending.input.column_requests.extend(requests);
        }
    }

    pub fn control(&self, dim: Entity) -> &[ToDim] {
        self.0
            .get(&dim)
            .map_or(&[], |pending| pending.input.control.as_slice())
    }

    pub fn serverbound(&self, dim: Entity) -> &[InboundPlayerPacket] {
        self.0
            .get(&dim)
            .map_or(&[], |pending| pending.input.serverbound.as_slice())
    }

    pub fn set_unobserved(&mut self, dim: Entity, unobserved: PacketIds) {
        if let Some(pending) = self.0.get_mut(&dim) {
            pending.unobserved = unobserved;
        }
    }

    pub(crate) fn is_unobserved(&self, dim: Entity, id: i32) -> bool {
        self.0
            .get(&dim)
            .is_some_and(|pending| pending.unobserved.contains(id))
    }
}

pub(crate) fn dim_inputs_pending(inputs: Res<DimInputs>) -> bool {
    inputs.0.values().any(|pending| !pending.input.is_empty())
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ArrivalKey {
    arrival: Instant,
    session: u32,
    index: usize,
}

pub fn route_dim_inputs(
    mut inputs: ResMut<DimInputs>,
    mut routed: MessageWriter<RoutedInput>,
    mut keys: Local<Vec<ArrivalKey>>,
) {
    let mut peak = 0;
    for (&dim, pending) in &mut inputs.0 {
        if !pending.input.is_empty() {
            sort_by_arrival(&mut pending.input.serverbound, &mut keys);
            peak = keys.len().max(peak);
            routed.write(mem::replace(&mut pending.input, RoutedInput::new(dim)));
        }
    }
    clear_scratch_to_peak(&mut keys, peak);
}

fn sort_by_arrival(packets: &mut [InboundPlayerPacket], keys: &mut Vec<ArrivalKey>) {
    keys.clear();
    keys.extend(
        packets
            .iter()
            .enumerate()
            .map(|(index, packet)| ArrivalKey {
                arrival: packet.arrival,
                session: packet.session.0,
                index,
            }),
    );
    if keys.is_sorted() {
        return;
    }
    keys.sort_unstable();
    for place in 0..packets.len() {
        let mut from = place;
        while let Some(key) = keys.get(from) {
            from = key.index;
            if from >= place {
                break;
            }
        }
        if let Some(key) = keys.get_mut(place) {
            key.index = from;
        }
        if let Ok([here, next]) = packets.get_disjoint_mut([place, from]) {
            mem::swap(here, next);
        }
    }
}

pub struct DimInputsPlugin;

impl Plugin for DimInputsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DimInputs>();
        app.add_message::<DimOpened>();
        app.add_message::<DimClosed>();
        app.add_message::<RoutedInput>();
        app.add_systems(
            TickDimensions,
            route_dim_inputs
                .run_if(dim_inputs_pending)
                .in_set(TickDimensionsSet::Route),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::Bytes;
    use mcrs_minecraft_engine_packet_events::Trigger;
    use mcrs_minecraft_engine_session::PlayerSession;
    use mcrs_minecraft_protocol::game::ServerboundKeepAlive;
    use std::time::Duration;

    #[test]
    fn packets_are_routed_by_arrival_then_session_and_keep_the_order_of_a_session() {
        let start = Instant::now();
        let mut packets: Vec<InboundPlayerPacket> = (0..600u16)
            .map(|seq| InboundPlayerPacket {
                session: PlayerSession(u32::from(seq % 7)),
                id: i32::from(seq),
                data: Bytes::new(),
                trigger: Trigger::of::<ServerboundKeepAlive>(),
                arrival: start + Duration::from_millis(u64::from(seq) * 37 % 11),
            })
            .collect();
        let order = |packets: &[InboundPlayerPacket]| -> Vec<(Instant, u32, i32)> {
            packets
                .iter()
                .map(|packet| (packet.arrival, packet.session.0, packet.id))
                .collect()
        };
        let mut expected = order(&packets);
        expected.sort();

        sort_by_arrival(&mut packets, &mut Vec::new());

        assert_eq!(order(&packets), expected);
    }
}
