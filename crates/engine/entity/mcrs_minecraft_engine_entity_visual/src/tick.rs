use bevy_ecs::prelude::*;
use bevy_ecs::query::{AnyOf, QueryData};
use bevy_ecs::relationship::RelationshipTarget;
use bevy_ecs::system::SystemParam;
use glam::DVec3;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_entity::{Passengers, Player, Riding};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::{FallFlying, ShownHealth};
use mcrs_minecraft_entity_visual::{
    ClientEntity, DrawnAt, EntityForm, EntityFormQuery, KindTicks, Living, LivingTick, Motion,
    PlayerPoseTicks, Seat, SeatSlot, SeatVehicle, TickRun, tick_entity,
};
use mcrs_minecraft_motion_state::{Age, Transform};
use mcrs_minecraft_server_ticking::ServerTicking;
use mcrs_voxel::ColumnPos;

use crate::host_entity::{HostOf, HostTick};
use crate::ticking_area::TickingArea;

#[must_use]
pub fn in_ticking_area<A: TickingArea>(area: Option<&A>, position: DVec3) -> bool {
    let column = ColumnPos::new(
        (position.x.floor() as i32) >> 4,
        (position.z.floor() as i32) >> 4,
    );
    area.is_none_or(|area| area.holds(column))
}

pub(crate) fn tick_entities<A: TickingArea>(
    area: Option<Res<A>>,
    ticking: Res<ServerTicking>,
    game_time: Option<Res<GameTime>>,
    riders: Riders,
    roots: Query<Entity, (With<ClientEntity>, Without<Riding>, Without<HostTick>)>,
    hosts: Query<(Entity, &HostTick)>,
    mut entities: Populated<Ticked>,
    mut pending: Local<Vec<(Entity, Carrier)>>,
    mut scan: Local<Vec<Entity>>,
) {
    let step = Step {
        area: area.as_deref(),
        ticking: &ticking,
        game_time: game_time.map_or(0, |time| time.0),
        riders: &riders,
    };
    for root in &roots {
        pending.push((root, Carrier::None));
        step.drain(entities.reborrow(), &mut pending, &mut scan);
    }
    for (host, tick) in &hosts {
        let stopped = match *tick {
            HostTick::Alone => false,
            HostTick::After(vehicle) => entities
                .get(vehicle)
                .is_ok_and(|vehicle| *vehicle.run == TickRun::Stopped),
            HostTick::Stopped => true,
            HostTick::Held => continue,
        };
        let carrier = if stopped {
            Carrier::Idle
        } else {
            Carrier::None
        };
        pending.push((host, carrier));
        step.drain(entities.reborrow(), &mut pending, &mut scan);
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Carrier {
    None,
    Seat(Seat, SeatSlot),
    Idle,
}

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct Ticked {
    kind: &'static EntityType,
    place: AnyOf<(&'static mut Transform, &'static mut DrawnAt)>,
    motion: &'static mut Motion,
    age: &'static mut Age,
    living: Option<&'static mut Living>,
    form: EntityFormQuery,
    health: Option<&'static ShownHealth>,
    fall_flying: Option<&'static FallFlying>,
    pose_ticks: Option<&'static mut PlayerPoseTicks>,
    kind_ticks: &'static mut KindTicks,
    run: &'static mut TickRun,
}

struct Step<'a, A> {
    area: Option<&'a A>,
    ticking: &'a ServerTicking,
    game_time: i64,
    riders: &'a Riders<'a, 'a>,
}

impl<A: TickingArea> Step<'_, A> {
    fn drain(
        &self,
        mut entities: Query<Ticked>,
        pending: &mut Vec<(Entity, Carrier)>,
        scan: &mut Vec<Entity>,
    ) {
        while let Some((id, carrier)) = pending.pop() {
            self.visit(entities.reborrow(), id, carrier, pending, scan);
        }
    }

    fn visit(
        &self,
        mut entities: Query<Ticked>,
        id: Entity,
        carrier: Carrier,
        pending: &mut Vec<(Entity, Carrier)>,
        scan: &mut Vec<Entity>,
    ) {
        let Ok(mut item) = entities.get_mut(id) else {
            return;
        };
        let (mut transform, mut drawn_at) = item.place;
        let DrawnAt(placed) = (transform.as_deref(), drawn_at.as_deref()).into();
        let is_player = *item.kind == EntityType::Player;
        let ticks = self.ticking.runs()
            || is_player
            || matches!(carrier, Carrier::Seat(..))
            || self.riders.carry_a_player(id, scan);
        let loaded = is_player || in_ticking_area(self.area, placed.translation);
        let ran = ticks && loaded && !matches!(carrier, Carrier::Idle);
        item.run.set_if_neq(if ran {
            TickRun::Ticks
        } else {
            TickRun::Stopped
        });
        let next = if ran {
            let form = EntityForm::from(item.form);
            let mut living = item.living;
            let mut moved = tick_entity(
                *item.kind,
                placed,
                &mut item.motion,
                &mut item.age,
                living.as_deref_mut().map(|living| LivingTick {
                    living,
                    pose: form.pose,
                    baby: form.baby,
                    health: item.health.copied().unwrap_or_default(),
                }),
                self.ticking.tick_speed(),
            );
            if let Some(mut pose_ticks) = item.pose_ticks {
                pose_ticks.advance(form.pose, item.fall_flying.copied().unwrap_or_default());
            }
            let mut ticks = *item.kind_ticks;
            if let Some(kind_data) = &form.kind_data {
                ticks.advance(kind_data);
            }
            item.kind_ticks.set_if_neq(ticks);
            let vehicle = SeatVehicle {
                kind: *item.kind,
                form,
                ticks,
                walk: living.as_deref().map(|living| &living.walk),
            };
            if let Carrier::Seat(seat, slot) = carrier {
                moved.translation = seat.position(vehicle, slot);
            }
            if let Some(transform) = &mut transform {
                transform.set_if_neq(moved);
            }
            if let Some(drawn_at) = &mut drawn_at {
                drawn_at.set_if_neq(DrawnAt(moved));
            }
            Some(Seat::of(vehicle, &moved, self.game_time))
        } else {
            None
        };
        let count = self.riders.passengers_of(id).count();
        let first = pending.len();
        for (index, passenger) in self.riders.passengers_of(id).enumerate() {
            let carrier = next.map_or(Carrier::Idle, |seat| {
                Carrier::Seat(seat, SeatSlot { index, count })
            });
            pending.push((passenger, carrier));
        }
        if let Some(pushed) = pending.get_mut(first..) {
            pushed.reverse();
        }
    }
}

#[derive(SystemParam)]
pub(crate) struct Riders<'w, 's> {
    hosts: Query<'w, 's, &'static HostOf>,
    passengers: Query<'w, 's, &'static Passengers>,
    kinds: Query<'w, 's, (Option<&'static EntityType>, Has<Player>)>,
}

impl Riders<'_, '_> {
    fn passengers_of(&self, vehicle: Entity) -> impl Iterator<Item = Entity> + '_ {
        let vehicle = self.hosts.get(vehicle).map_or(vehicle, |host| host.0);
        self.passengers
            .get(vehicle)
            .into_iter()
            .flat_map(RelationshipTarget::iter)
    }

    fn carry_a_player(&self, vehicle: Entity, scan: &mut Vec<Entity>) -> bool {
        scan.clear();
        scan.extend(self.passengers_of(vehicle));
        while let Some(passenger) = scan.pop() {
            let is_player = self
                .kinds
                .get(passenger)
                .is_ok_and(|(kind, player)| player || kind == Some(&EntityType::Player));
            if is_player {
                return true;
            }
            scan.extend(self.passengers_of(passenger));
        }
        false
    }
}
