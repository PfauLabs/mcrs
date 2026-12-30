use std::f32::consts::PI;

use glam::DVec3;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_entity::attribute_bases;
use mcrs_minecraft_entity_kind::EntitySize;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_numeric as numeric;
use mcrs_minecraft_pose::{Pose, Scaling};
use mcrs_minecraft_trig::{Sine, radians_from_degrees};

use crate::entity_form::{EntityForm, KindData};
use crate::walk::Walk;

use EntityType as T;

const HORSE_STANDING: u8 = 0x20;
const POLAR_BEAR_STAND_TICKS: u8 = 6;
const SHULKER_PEEK_UNIT: f32 = 0.01;
const SHULKER_PEEK_STEP: f32 = 0.05;
const SLEEPING_SIZE: EntitySize = EntitySize::new(0.2, 0.2, 0.2);
const NO_SIZE: EntitySize = EntitySize::new(0.0, 0.0, 0.0);
const INTERACTION_EYE_FACTOR: f32 = 0.85;
const BURIED_WARDEN_HEIGHT: f32 = 1.0;
const BURIED_WARDEN_EYE_HEIGHT: f32 = 0.85;
const HUMANOID_VEHICLE: f64 = 0.6;
const SNIFFER_DIGGING_HEIGHT: f32 = 1.75 - 0.4;
const SNIFFER_DIGGING_EYE_HEIGHT: f32 = 0.81;
const CAMEL_HEIGHT: f32 = 2.375;
const CAMEL_SITTING_DROP: f32 = 1.43;
const CAMEL_SITTING_EYE_HEIGHT: f32 = 0.845;
const CAMEL_BABY: EntitySize = EntitySize::new(0.95, 1.4, 1.38);
const CAMEL_BABY_SITTING: EntitySize = EntitySize::new(0.95, 0.425, 0.41);
const CAMEL_SEAT_DROP: f32 = 0.2;
const CAMEL_ADULT_ANCHOR: f64 = 0.375;
const CAMEL_BABY_ANCHOR: f64 = 0.09375;
const CAMEL_FRONT_Z: f32 = 0.5;
const CAMEL_BACK_Z: f32 = -0.7;
const BOAT_FRONT_Z: f32 = 0.2;
const BOAT_BACK_Z: f32 = -0.6;
const CHEST_BOAT_Z: f32 = 0.15;
const ANIMAL_Z_SHIFT: f32 = 0.2;
const RAFT_SEAT: f32 = 0.888_888_9;
const MINECART_SEAT: f32 = 0.1875;
const CUBE_SEAT_DROP: f64 = 0.015_625;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KindTicks {
    pub stand: f32,
    pub previous_stand: f32,
    pub stand_ticks: u8,
    pub previous_stand_ticks: u8,
    pub peek: f32,
}

impl KindTicks {
    pub const LARGEST: Self = Self {
        stand: 0.0,
        previous_stand: 0.0,
        stand_ticks: POLAR_BEAR_STAND_TICKS,
        previous_stand_ticks: POLAR_BEAR_STAND_TICKS,
        peek: 1.0,
    };

    pub fn advance(&mut self, kind_data: &KindData) {
        match *kind_data {
            KindData::HorseFlags(flags) => {
                let u = self.stand;
                self.previous_stand = u;
                self.stand = if flags & HORSE_STANDING != 0 {
                    (u + ((1.0 - u) * 0.4 + 0.05)).min(1.0)
                } else {
                    (u + ((0.8 * u * u * u - u) * 0.6 - 0.05)).max(0.0)
                };
            }
            KindData::Standing(standing) => {
                self.previous_stand_ticks = self.stand_ticks;
                self.stand_ticks = if standing {
                    self.stand_ticks
                        .saturating_add(1)
                        .min(POLAR_BEAR_STAND_TICKS)
                } else {
                    self.stand_ticks.saturating_sub(1)
                };
            }
            KindData::Shulker { peek, .. } => {
                let target = f32::from(peek) * SHULKER_PEEK_UNIT;
                self.peek = numeric::clamp_f32(
                    target,
                    self.peek - SHULKER_PEEK_STEP,
                    self.peek + SHULKER_PEEK_STEP,
                );
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SeatVehicle<'a> {
    pub kind: EntityType,
    pub form: EntityForm,
    pub ticks: KindTicks,
    pub walk: Option<&'a Walk>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeatSlot {
    pub index: usize,
    pub count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seat {
    position: DVec3,
    yaw: f32,
    shape: Shape,
    rule: Rule,
}

impl Seat {
    #[must_use]
    pub fn of(vehicle: SeatVehicle<'_>, at: &Transform, game_time: i64) -> Self {
        let ride = ride(vehicle.kind);
        let shape = shape(vehicle, ride);
        let form = vehicle.form;
        let sc = if form.baby.0 {
            form.scale.0 as f32 * ride.age_scale
        } else {
            form.scale.0 as f32
        };
        let rule = match (ride.own, form.kind_data) {
            (Own::Boat { chest }, _) => Rule::Boat {
                seat: EntitySize::of(vehicle.kind).height / 3.0,
                chest,
            },
            (Own::Raft { chest }, _) => Rule::Boat {
                seat: EntitySize::of(vehicle.kind).height * RAFT_SEAT,
                chest,
            },
            (Own::Minecart, _) => Rule::Minecart,
            (Own::Camel, Some(KindData::LastPoseTick(last_pose_tick))) => Rule::Camel(Camel {
                sc,
                height: shape.size.height,
                baby: form.baby.0,
                last_pose_tick,
                game_time,
            }),
            (Own::Horse, _) => Rule::Horse {
                stand: vehicle.ticks.previous_stand,
                sc,
            },
            (Own::Strider, _) => {
                let walk = vehicle.walk.copied().unwrap_or_default();
                let angle = Sine::Nearest.cos(f64::from(walk.position * walk.scale * 1.5));
                let lift = 0.12 * angle * 2.0 * walk.speed.current.min(0.25);
                Rule::Strider { lift: lift * sc }
            }
            (Own::Cube, Some(KindData::Size(size))) => Rule::Cube {
                seat: f64::from(shape.size.height)
                    - CUBE_SEAT_DROP * f64::from(size) * f64::from(sc),
            },
            _ => Rule::Points,
        };
        Self {
            position: at.translation,
            yaw: at.rotation.yaw(),
            shape,
            rule,
        }
    }

    #[must_use]
    pub fn position(&self, passenger: SeatVehicle<'_>, slot: SeatSlot) -> DVec3 {
        let rider = ride(passenger.kind);
        let point = self.point(slot, rider);
        let below = match rider.spider {
            Some(lift) => {
                let own = shape(passenger, rider);
                if self.shape.size.width <= own.size.width {
                    DVec3::new(0.0, lift * f64::from(passenger.form.scale.0 as f32), 0.0)
                } else {
                    own.vehicle()
                }
            }
            None => shape(passenger, rider).vehicle(),
        };
        self.position + turn(point, self.yaw) + self.stand_term() - below
    }

    fn stand_term(&self) -> DVec3 {
        match self.rule {
            Rule::Horse { stand, sc } => {
                let u = f64::from(stand);
                let sc = f64::from(sc);
                turn(DVec3::new(0.0, 0.15 * u * sc, -0.7 * u * sc), self.yaw)
            }
            _ => DVec3::ZERO,
        }
    }

    fn point(&self, slot: SeatSlot, rider: Ride) -> DVec3 {
        match self.rule {
            Rule::Points => self.shape.passenger(slot.index),
            Rule::Boat { seat, chest } => {
                let z = if slot.count <= 1 {
                    if chest { CHEST_BOAT_Z } else { 0.0 }
                } else {
                    let z = if slot.index == 0 {
                        BOAT_FRONT_Z
                    } else {
                        BOAT_BACK_Z
                    };
                    if rider.animal { z + ANIMAL_Z_SHIFT } else { z }
                };
                DVec3::new(0.0, f64::from(seat), f64::from(z))
            }
            Rule::Minecart if rider.sits_low => DVec3::ZERO,
            Rule::Minecart => DVec3::new(0.0, f64::from(MINECART_SEAT), 0.0),
            Rule::Camel(camel) => camel.point(slot, rider.animal),
            Rule::Horse { .. } => self.shape.passenger(slot.index),
            Rule::Strider { lift } => {
                self.shape.passenger(slot.index) + DVec3::new(0.0, f64::from(lift), 0.0)
            }
            Rule::Cube { seat } => DVec3::new(0.0, seat, 0.0),
        }
    }
}

fn turn(point: DVec3, yaw: f32) -> DVec3 {
    let angle = radians_from_degrees(-yaw);
    let c = f64::from(Sine::Nearest.cos(angle));
    let s = f64::from(Sine::Nearest.sin(angle));
    DVec3::new(
        point.x * c + point.z * s,
        point.y,
        point.z * c - point.x * s,
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Rule {
    Points,
    Boat { seat: f32, chest: bool },
    Minecart,
    Camel(Camel),
    Horse { stand: f32, sc: f32 },
    Strider { lift: f32 },
    Cube { seat: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Camel {
    sc: f32,
    height: f32,
    baby: bool,
    last_pose_tick: i64,
    game_time: i64,
}

impl Camel {
    fn point(self, slot: SeatSlot, animal: bool) -> DVec3 {
        let sc = self.sc;
        let full = sc * CAMEL_SITTING_DROP;
        let gap = full - sc * CAMEL_SEAT_DROP;
        let low = full - gap;
        let mut anchor = f64::from(self.height)
            - if self.baby {
                CAMEL_BABY_ANCHOR
            } else {
                CAMEL_ADULT_ANCHOR
            };
        let sits = self.last_pose_tick < 0;
        let elapsed = self
            .game_time
            .saturating_sub(self.last_pose_tick.saturating_abs());
        let front = slot.index == 0;
        let length: u8 = if sits { 40 } else { 52 };
        if elapsed < i64::from(length) {
            let length = f32::from(length);
            let half: f32 = match (sits, front) {
                (true, _) => 28.0,
                (false, true) => 24.0,
                (false, false) => 32.0,
            };
            let flex: f32 = match (sits, front) {
                (true, true) => 0.5,
                (true, false) => 0.1,
                (false, true) => 0.6,
                (false, false) => 0.35,
            };
            let q = numeric::clamp_f32(elapsed as f32, 0.0, length);
            let bent = full - flex * gap;
            let early = q < half;
            let part = if early {
                q / half
            } else {
                (q - half) / (length - half)
            };
            let rise = match (sits, early) {
                (true, true) => numeric::lerp(part, full, bent),
                (true, false) => numeric::lerp(part, bent, low),
                (false, true) => numeric::lerp(part, low - full, low - bent),
                (false, false) => numeric::lerp(part, low - bent, 0.0),
            };
            anchor += f64::from(rise);
        } else if sits {
            anchor += f64::from(low);
        }
        let mut z = if slot.count > 1 && slot.index > 0 {
            CAMEL_BACK_Z
        } else {
            CAMEL_FRONT_Z
        };
        if slot.count > 1 && animal {
            z += ANIMAL_Z_SHIFT;
        }
        DVec3::new(0.0, f64::from(anchor as f32), f64::from(z * sc))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Factor {
    width: f32,
    height: f32,
}

impl Factor {
    const ONE: Self = Self::both(1.0);

    const fn both(value: f32) -> Self {
        Self {
            width: value,
            height: value,
        }
    }

    fn size(self, size: EntitySize) -> EntitySize {
        EntitySize::new(
            size.width * self.width,
            size.height * self.height,
            size.eye_height * self.height,
        )
    }

    fn point(self, point: DVec3) -> DVec3 {
        DVec3::new(
            point.x * f64::from(self.width),
            point.y * f64::from(self.height),
            point.z * f64::from(self.width),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Points {
    List(&'static [DVec3]),
    One(DVec3),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Shape {
    size: EntitySize,
    passengers: Points,
    vehicle: DVec3,
    factors: [Factor; 3],
}

impl Shape {
    fn new(base: EntitySize, passengers: Points, vehicle: f64, factors: [Factor; 3]) -> Self {
        Self {
            size: factors.iter().fold(base, |size, factor| factor.size(size)),
            passengers,
            vehicle: DVec3::new(0.0, vehicle, 0.0),
            factors,
        }
    }

    fn fixed(size: EntitySize, passenger: f32) -> Self {
        Self::new(size, Points::One(up(f(passenger))), 0.0, [Factor::ONE; 3])
    }

    fn passenger(&self, index: usize) -> DVec3 {
        let point = match self.passengers {
            Points::List(list) => list
                .get(index.min(list.len().saturating_sub(1)))
                .copied()
                .unwrap_or(DVec3::ZERO),
            Points::One(point) => point,
        };
        self.scale(point)
    }

    fn vehicle(&self) -> DVec3 {
        self.scale(self.vehicle)
    }

    fn scale(&self, point: DVec3) -> DVec3 {
        self.factors
            .iter()
            .fold(point, |point, factor| factor.point(point))
    }
}

#[must_use]
pub fn entity_size(kind: EntityType, form: EntityForm, ticks: &KindTicks) -> EntitySize {
    let vehicle = SeatVehicle {
        kind,
        form,
        ticks: KindTicks {
            stand_ticks: ticks.previous_stand_ticks,
            ..*ticks
        },
        walk: None,
    };
    shape(vehicle, ride(kind)).size
}

#[must_use]
pub fn entity_box(kind: EntityType, form: EntityForm, ticks: &KindTicks, at: DVec3) -> Aabb {
    if let Some(KindData::Shulker { attach_face, .. }) = form.kind_data {
        let side = form.scale.0 as f32;
        let opening = 0.5 - 0.5 * Sine::Nearest.sin(f64::from((0.5 + ticks.peek) * PI));
        let away = attach_face.opposite().normal().as_dvec3();
        return Aabb::of_entity(at, side, side).expand_towards(away * f64::from(opening * side));
    }
    let size = entity_size(kind, form, ticks);
    Aabb::of_entity(at, size.width, size.height)
}

fn shape(vehicle: SeatVehicle<'_>, ride: Ride) -> Shape {
    let form = vehicle.form;
    let type_size = EntitySize::of(vehicle.kind);
    if let Some(KindData::Interaction {
        width,
        height,
        size_received,
    }) = form.kind_data
    {
        let point = if size_received { height } else { 0.0 };
        let size = EntitySize::new(width, height, INTERACTION_EYE_FACTOR * point);
        return Shape::fixed(size, point);
    }
    if attribute_bases(vehicle.kind).is_none() {
        return adult_shape(type_size, ride, [Factor::ONE; 3]);
    }
    if form.pose == Pose::Sleeping {
        return Shape::fixed(SLEEPING_SIZE, SLEEPING_SIZE.height);
    }
    let scale = Factor::both(form.scale.0 as f32);
    let age = if form.baby.0 {
        Factor::both(ride.age_scale)
    } else {
        Factor::ONE
    };
    if let Some(replaced) = replaced_shape(vehicle, type_size, age, scale) {
        return replaced;
    }
    let state = state_factor(vehicle);
    let mut shape = match ride.baby {
        Some(baby) if form.baby.0 => Shape::new(
            baby.size.of(type_size),
            Points::One(baby.passenger),
            baby.vehicle,
            [Factor::ONE, state, scale],
        ),
        _ => adult_shape(type_size, ride, [age, state, scale]),
    };
    if let Some(eye_height) = ride.baby_eye_height.filter(|_| form.baby.0) {
        shape.size.eye_height = eye_height * state.height * scale.height;
    }
    shape
}

fn replaced_shape(
    vehicle: SeatVehicle<'_>,
    type_size: EntitySize,
    age: Factor,
    scale: Factor,
) -> Option<Shape> {
    let form = vehicle.form;
    Some(match (vehicle.kind, form.kind_data) {
        (EntityType::Player | EntityType::Mannequin, _) => {
            let dimensions = form.pose.player_dimensions();
            let factors = match dimensions.scaling {
                Scaling::Fixed => [Factor::ONE; 3],
                Scaling::Scalable => [Factor::ONE, Factor::ONE, scale],
            };
            let vehicle = match form.pose {
                Pose::FallFlying
                | Pose::Swimming
                | Pose::SpinAttack
                | Pose::Sleeping
                | Pose::Dying => 0.0,
                _ => HUMANOID_VEHICLE,
            };
            Shape::new(
                EntitySize::new(dimensions.width, dimensions.height, dimensions.eye_height),
                Points::One(up(f(dimensions.height))),
                vehicle,
                factors,
            )
        }
        (EntityType::ArmorStand, Some(KindData::Marker(true))) => Shape::fixed(NO_SIZE, 0.0),
        (EntityType::Warden, _) if matches!(form.pose, Pose::Digging | Pose::Emerging) => {
            let size = EntitySize::new(
                type_size.width,
                BURIED_WARDEN_HEIGHT,
                BURIED_WARDEN_EYE_HEIGHT,
            );
            Shape::fixed(size, size.height)
        }
        (EntityType::Camel | EntityType::CamelHusk, _) => {
            let size = match (form.baby.0, form.pose == Pose::Sitting) {
                (false, false) => type_size,
                (false, true) => EntitySize::new(
                    type_size.width,
                    CAMEL_HEIGHT - CAMEL_SITTING_DROP,
                    CAMEL_SITTING_EYE_HEIGHT,
                ),
                (true, false) => CAMEL_BABY,
                (true, true) => CAMEL_BABY_SITTING,
            };
            Shape::new(
                size,
                Points::One(DVec3::ZERO),
                0.0,
                [Factor::ONE, Factor::ONE, scale],
            )
        }
        (EntityType::Sniffer, Some(KindData::Digging(true))) => {
            let size = EntitySize::new(
                type_size.width,
                SNIFFER_DIGGING_HEIGHT,
                SNIFFER_DIGGING_EYE_HEIGHT,
            );
            Shape::new(
                size,
                Points::One(up(f(size.height))),
                0.0,
                [age, Factor::ONE, scale],
            )
        }
        _ => return None,
    })
}

fn adult_shape(size: EntitySize, ride: Ride, factors: [Factor; 3]) -> Shape {
    let passengers = if ride.passengers.is_empty() {
        Points::One(up(f(size.height)))
    } else {
        Points::List(ride.passengers)
    };
    Shape::new(size, passengers, ride.vehicle, factors)
}

fn state_factor(vehicle: SeatVehicle<'_>) -> Factor {
    match (vehicle.kind, vehicle.form.kind_data) {
        (EntityType::Goat, _) if vehicle.form.pose == Pose::LongJumping => Factor::both(0.7),
        (EntityType::Phantom, Some(KindData::Size(size))) => Factor::both(1.0 + 0.15 * size as f32),
        (EntityType::Pufferfish, Some(KindData::PuffState(state))) => Factor::both(match state {
            0 => 0.5,
            1 => 0.7,
            _ => 1.0,
        }),
        (EntityType::Salmon, Some(KindData::SizeType(size))) => {
            Factor::both(match size.clamp(0, 2) {
                0 => 0.5,
                2 => 1.5,
                _ => 1.0,
            })
        }
        (
            EntityType::Slime | EntityType::MagmaCube | EntityType::SulfurCube,
            Some(KindData::Size(size)),
        ) => Factor::both(size as f32),
        (
            EntityType::Shulker,
            Some(KindData::Shulker {
                attach_face: Direction::Down,
                ..
            }),
        ) => Factor {
            width: 1.0,
            height: 1.0 + vehicle.ticks.peek,
        },
        (EntityType::PolarBear, _) => Factor {
            width: 1.0,
            height: 1.0 + f32::from(vehicle.ticks.stand_ticks) / 6.0,
        },
        _ => Factor::ONE,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Own {
    None,
    Boat { chest: bool },
    Raft { chest: bool },
    Minecart,
    Camel,
    Horse,
    Strider,
    Cube,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum BabySize {
    Box { width: f32, height: f32 },
    Scaled(f32),
}

impl BabySize {
    fn of(self, adult: EntitySize) -> EntitySize {
        match self {
            Self::Box { width, height } => EntitySize::new(width, height, adult.eye_height),
            Self::Scaled(k) => Factor::both(k).size(adult),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct BabyBox {
    passenger: DVec3,
    vehicle: f64,
    size: BabySize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Ride {
    passengers: &'static [DVec3],
    vehicle: f64,
    age_scale: f32,
    baby: Option<BabyBox>,
    baby_eye_height: Option<f32>,
    own: Own,
    animal: bool,
    sits_low: bool,
    spider: Option<f64>,
}

const DEFAULT_RIDE: Ride = Ride {
    passengers: &[],
    vehicle: 0.0,
    age_scale: 0.5,
    baby: None,
    baby_eye_height: None,
    own: Own::None,
    animal: false,
    sits_low: false,
    spider: None,
};

fn ride(kind: EntityType) -> Ride {
    RIDES
        .get(usize::from(kind.id().number()))
        .copied()
        .unwrap_or(DEFAULT_RIDE)
}

#[must_use]
pub fn is_boat(kind: EntityType) -> bool {
    matches!(ride(kind).own, Own::Boat { .. } | Own::Raft { .. })
}

#[derive(Clone, Copy)]
enum Edit {
    Passengers(&'static [DVec3]),
    Vehicle(f64),
    AgeScale(f32),
    Baby(BabyBox),
    BabyEyeHeight(f32),
    Own(Own),
    Animal,
    SitsLow,
    Spider(f64),
}

impl Edit {
    const fn apply(self, ride: &mut Ride) {
        match self {
            Self::Passengers(points) => ride.passengers = points,
            Self::Vehicle(y) => ride.vehicle = y,
            Self::AgeScale(scale) => ride.age_scale = scale,
            Self::Baby(baby) => ride.baby = Some(baby),
            Self::BabyEyeHeight(height) => ride.baby_eye_height = Some(height),
            Self::Own(own) => ride.own = own,
            Self::Animal => ride.animal = true,
            Self::SitsLow => ride.sits_low = true,
            Self::Spider(lift) => ride.spider = Some(lift),
        }
    }
}

const fn f(value: f32) -> f64 {
    value as f64
}

const fn up(y: f64) -> DVec3 {
    DVec3::new(0.0, y, 0.0)
}

const fn baby(width: f32, height: f32, passenger: DVec3) -> Edit {
    Edit::Baby(BabyBox {
        passenger,
        vehicle: 0.0,
        size: BabySize::Box { width, height },
    })
}

const fn scaled(k: f32, passenger: DVec3) -> Edit {
    Edit::Baby(BabyBox {
        passenger,
        vehicle: 0.0,
        size: BabySize::Scaled(k),
    })
}

const fn zombie_baby(vehicle: f32) -> Edit {
    Edit::Baby(BabyBox {
        passenger: up(f(0.98)),
        vehicle: f(vehicle),
        size: BabySize::Box {
            width: 0.49,
            height: 0.98,
        },
    })
}

const fn times(point: DVec3, factor: f32) -> DVec3 {
    DVec3::new(
        point.x * f(factor),
        point.y * f(factor),
        point.z * f(factor),
    )
}

const BOATS: &[EntityType] = &[
    T::AcaciaBoat,
    T::BirchBoat,
    T::CherryBoat,
    T::DarkOakBoat,
    T::JungleBoat,
    T::MangroveBoat,
    T::OakBoat,
    T::PaleOakBoat,
    T::PoplarBoat,
    T::SpruceBoat,
];

const CHEST_BOATS: &[EntityType] = &[
    T::AcaciaChestBoat,
    T::BirchChestBoat,
    T::CherryChestBoat,
    T::DarkOakChestBoat,
    T::JungleChestBoat,
    T::MangroveChestBoat,
    T::OakChestBoat,
    T::PaleOakChestBoat,
    T::PoplarChestBoat,
    T::SpruceChestBoat,
];

const MINECARTS: &[EntityType] = &[
    T::Minecart,
    T::ChestMinecart,
    T::FurnaceMinecart,
    T::HopperMinecart,
    T::TntMinecart,
    T::SpawnerMinecart,
    T::CommandBlockMinecart,
];

const HORSES: &[EntityType] = &[
    T::Horse,
    T::Donkey,
    T::Mule,
    T::SkeletonHorse,
    T::ZombieHorse,
];

const ANIMALS: &[EntityType] = &[
    T::Armadillo,
    T::Axolotl,
    T::Bee,
    T::Camel,
    T::CamelHusk,
    T::Cat,
    T::Chicken,
    T::Cow,
    T::Donkey,
    T::Fox,
    T::Frog,
    T::Goat,
    T::HappyGhast,
    T::Hoglin,
    T::Horse,
    T::Llama,
    T::Mooshroom,
    T::Mule,
    T::Nautilus,
    T::Ocelot,
    T::Panda,
    T::Parrot,
    T::Pig,
    T::PolarBear,
    T::Rabbit,
    T::Sheep,
    T::SkeletonHorse,
    T::Sniffer,
    T::Strider,
    T::TraderLlama,
    T::Turtle,
    T::Wolf,
    T::ZombieHorse,
    T::ZombieNautilus,
];

const EDITS: &[(&[EntityType], Edit)] = &[
    (&[T::Cat], Edit::Passengers(&[up(f(0.5125))])),
    (
        &[T::Chicken],
        Edit::Passengers(&[DVec3::new(0.0, 0.7, -0.1)]),
    ),
    (
        &[T::Cow, T::Mooshroom],
        Edit::Passengers(&[up(f(1.368_75))]),
    ),
    (&[T::Donkey], Edit::Passengers(&[up(f(1.1125))])),
    (
        &[
            T::Drowned,
            T::Frostbite,
            T::Piglin,
            T::PiglinBrute,
            T::Zombie,
        ],
        Edit::Passengers(&[up(f(2.0125))]),
    ),
    (&[T::ElderGuardian], Edit::Passengers(&[up(f(2.350_625))])),
    (&[T::Enderman], Edit::Passengers(&[up(f(2.806_25))])),
    (
        &[T::Endermite, T::Silverfish],
        Edit::Passengers(&[up(f(0.2375))]),
    ),
    (&[T::EnderDragon], Edit::Passengers(&[up(f(3.0))])),
    (
        &[
            T::Evoker,
            T::Illusioner,
            T::Pillager,
            T::Vindicator,
            T::ZombifiedPiglin,
        ],
        Edit::Passengers(&[up(f(2.0))]),
    ),
    (
        &[T::Fox],
        Edit::Passengers(&[DVec3::new(0.0, 0.6375, -0.25)]),
    ),
    (
        &[T::Frog],
        Edit::Passengers(&[DVec3::new(0.0, 0.375, -0.25)]),
    ),
    (&[T::Ghast], Edit::Passengers(&[up(f(4.0625))])),
    (
        &[T::HappyGhast],
        Edit::Passengers(&[
            DVec3::new(0.0, 4.0, 1.7),
            DVec3::new(-1.7, 4.0, 0.0),
            DVec3::new(0.0, 4.0, -1.7),
            DVec3::new(1.7, 4.0, 0.0),
        ]),
    ),
    (&[T::Goat], Edit::Passengers(&[up(f(1.1125))])),
    (&[T::Guardian], Edit::Passengers(&[up(f(0.975))])),
    (
        &[T::Hoglin, T::Zoglin],
        Edit::Passengers(&[up(f(1.493_75))]),
    ),
    (&[T::Horse], Edit::Passengers(&[up(f(1.443_75))])),
    (&[T::Husk], Edit::Passengers(&[up(f(2.075))])),
    (
        &[T::Llama, T::TraderLlama],
        Edit::Passengers(&[DVec3::new(0.0, 1.37, -0.3)]),
    ),
    (MINECARTS, Edit::Passengers(&[up(f(MINECART_SEAT))])),
    (&[T::Mule], Edit::Passengers(&[up(f(1.2125))])),
    (
        &[T::Nautilus, T::ZombieNautilus],
        Edit::Passengers(&[up(f(1.1375))]),
    ),
    (&[T::Ocelot], Edit::Passengers(&[up(f(0.6375))])),
    (&[T::Parrot], Edit::Passengers(&[up(f(0.4625))])),
    (&[T::Phantom], Edit::Passengers(&[up(f(0.3375))])),
    (&[T::Pig], Edit::Passengers(&[up(f(0.868_75))])),
    (
        &[T::Ravager],
        Edit::Passengers(&[DVec3::new(0.0, 2.2625, -0.0625)]),
    ),
    (&[T::Sheep], Edit::Passengers(&[up(f(1.2375))])),
    (
        &[T::SkeletonHorse, T::ZombieHorse],
        Edit::Passengers(&[up(f(1.318_75))]),
    ),
    (&[T::Sniffer], Edit::Passengers(&[up(f(2.093_75))])),
    (&[T::Spider], Edit::Passengers(&[up(f(0.765))])),
    (
        &[T::Turtle],
        Edit::Passengers(&[DVec3::new(0.0, 0.556_25, -0.25)]),
    ),
    (&[T::Vex], Edit::Passengers(&[up(f(0.7375))])),
    (&[T::Warden], Edit::Passengers(&[up(f(3.15))])),
    (&[T::Witch], Edit::Passengers(&[up(f(2.2625))])),
    (
        &[T::Wolf],
        Edit::Passengers(&[DVec3::new(0.0, 0.818_75, -0.0625)]),
    ),
    (&[T::ZombieVillager], Edit::Passengers(&[up(f(2.125))])),
    (&[T::Allay, T::Vex], Edit::Vehicle(f(-0.04))),
    (&[T::Ghast, T::HappyGhast], Edit::Vehicle(f(-0.5))),
    (&[T::Phantom], Edit::Vehicle(f(0.125))),
    (&[T::Giant], Edit::Vehicle(f(3.75))),
    (&[T::WitherSkeleton], Edit::Vehicle(f(0.875))),
    (
        &[
            T::Bogged,
            T::Skeleton,
            T::Stray,
            T::Parched,
            T::Drowned,
            T::Frostbite,
            T::Husk,
            T::Piglin,
            T::PiglinBrute,
            T::Zombie,
            T::ZombieVillager,
            T::ZombifiedPiglin,
        ],
        Edit::Vehicle(f(0.7)),
    ),
    (
        &[T::Evoker, T::Illusioner, T::Pillager, T::Vindicator],
        Edit::Vehicle(f(0.6)),
    ),
    (&[T::Turtle], Edit::AgeScale(0.3)),
    (&[T::Dolphin], Edit::AgeScale(0.65)),
    (&[T::Camel, T::CamelHusk], Edit::AgeScale(0.6)),
    (&[T::Goat], Edit::AgeScale(0.55)),
    (&[T::HappyGhast], Edit::AgeScale(0.2375)),
    (&[T::Armadillo], Edit::AgeScale(0.6)),
    (&[T::ArmorStand], Edit::AgeScale(0.5)),
    (&[T::Pig], baby(0.45, 0.45, up(f(0.5)))),
    (&[T::Nautilus], scaled(0.5, up(f(0.5)))),
    (&[T::Squid, T::GlowSquid], baby(0.5, 0.5, up(f(0.5)))),
    (&[T::Cow, T::Mooshroom], baby(0.45, 0.7, up(f(0.75)))),
    (&[T::Sheep], baby(0.45, 0.65, up(f(0.5625)))),
    (&[T::Panda], scaled(0.5, up(f(0.5625)))),
    (&[T::Chicken], baby(0.3, 0.4, up(f(0.375)))),
    (&[T::Fox], scaled(0.6, up(f(0.375)))),
    (&[T::Goat], baby(0.45, 0.65, up(f(0.531_25)))),
    (&[T::Wolf], baby(0.3, 0.425, up(f(0.4375)))),
    (&[T::Ocelot, T::Cat], baby(0.3, 0.35, up(f(0.3125)))),
    (&[T::Dolphin], scaled(0.65, up(f(0.3125)))),
    (&[T::PolarBear], baby(0.7, 0.7, up(f(0.625)))),
    (&[T::Axolotl], baby(0.375, 0.21, up(f(0.1875)))),
    (&[T::Hoglin, T::Zoglin], baby(0.75, 0.85, up(f(0.875)))),
    (&[T::Strider], baby(0.45, 0.85, up(f(0.656_25)))),
    (&[T::Rabbit], baby(0.24, 0.4, up(f(0.4)))),
    (&[T::Villager], baby(0.49, 0.98, up(f(0.98)))),
    (
        &[
            T::Zombie,
            T::Frostbite,
            T::Drowned,
            T::Husk,
            T::ZombifiedPiglin,
            T::Piglin,
        ],
        zombie_baby(0.1875),
    ),
    (&[T::ZombieVillager], zombie_baby(0.125)),
    (
        &[T::Turtle],
        scaled(0.3, times(DVec3::new(0.0, f(0.4), f(-0.25)), 0.3)),
    ),
    (&[T::SulfurCube], scaled(1.0, DVec3::ZERO)),
    (&[T::Horse], scaled(0.7, times(up(f(1.6 - 0.125)), 0.7))),
    (
        &[T::ZombieHorse, T::SkeletonHorse],
        scaled(0.7, times(up(f(1.6 - 0.25)), 0.7)),
    ),
    (
        &[T::Llama, T::TraderLlama],
        scaled(0.5, times(DVec3::new(0.0, f(1.87 - 0.25), f(-0.3)), 0.5)),
    ),
    (
        &[T::Donkey],
        scaled(0.5, times(DVec3::new(0.0, f(1.531_25), f(-0.3125)), 0.5)),
    ),
    (
        &[T::Mule],
        scaled(
            0.5,
            times(DVec3::new(0.0, f(1.6 + 0.031_25), f(-0.3125)), 0.5),
        ),
    ),
    (&[T::Pig], Edit::BabyEyeHeight(0.406_25)),
    (&[T::Squid, T::GlowSquid], Edit::BabyEyeHeight(0.37)),
    (&[T::Cow, T::Mooshroom], Edit::BabyEyeHeight(0.69)),
    (&[T::Sheep], Edit::BabyEyeHeight(0.656_25)),
    (&[T::Panda, T::Chicken], Edit::BabyEyeHeight(0.281_25)),
    (&[T::Goat], Edit::BabyEyeHeight(0.593_75)),
    (
        &[T::Fox, T::Wolf, T::Ocelot, T::Cat, T::PolarBear],
        Edit::BabyEyeHeight(0.343_75),
    ),
    (&[T::Dolphin, T::Axolotl], Edit::BabyEyeHeight(0.093_75)),
    (&[T::Hoglin, T::Zoglin], Edit::BabyEyeHeight(0.625)),
    (&[T::Strider], Edit::BabyEyeHeight(0.4375)),
    (&[T::Rabbit], Edit::BabyEyeHeight(0.39)),
    (&[T::Villager], Edit::BabyEyeHeight(0.63)),
    (
        &[T::Zombie, T::Frostbite, T::Drowned],
        Edit::BabyEyeHeight(0.775),
    ),
    (&[T::Husk], Edit::BabyEyeHeight(0.825)),
    (&[T::ZombifiedPiglin, T::Piglin], Edit::BabyEyeHeight(0.78)),
    (&[T::ZombieVillager], Edit::BabyEyeHeight(0.67)),
    (&[T::HappyGhast], Edit::BabyEyeHeight(0.468_75)),
    (&[T::Armadillo], Edit::BabyEyeHeight(0.218_75)),
    (&[T::ArmorStand], Edit::BabyEyeHeight(0.9875)),
    (BOATS, Edit::Own(Own::Boat { chest: false })),
    (CHEST_BOATS, Edit::Own(Own::Boat { chest: true })),
    (&[T::BambooRaft], Edit::Own(Own::Raft { chest: false })),
    (&[T::BambooChestRaft], Edit::Own(Own::Raft { chest: true })),
    (MINECARTS, Edit::Own(Own::Minecart)),
    (&[T::Camel, T::CamelHusk], Edit::Own(Own::Camel)),
    (HORSES, Edit::Own(Own::Horse)),
    (&[T::Strider], Edit::Own(Own::Strider)),
    (
        &[T::Slime, T::MagmaCube, T::SulfurCube],
        Edit::Own(Own::Cube),
    ),
    (ANIMALS, Edit::Animal),
    (&[T::Villager, T::WanderingTrader], Edit::SitsLow),
    (&[T::Spider], Edit::Spider(0.3125)),
    (&[T::CaveSpider], Edit::Spider(0.218_75)),
];

static RIDES: [Ride; EntityType::ALL.len()] = {
    let mut table = [DEFAULT_RIDE; EntityType::ALL.len()];
    let mut edits = EDITS;
    while let Some(((kinds, edit), rest)) = edits.split_first() {
        let mut kinds = *kinds;
        while let Some((kind, tail)) = kinds.split_first() {
            if let Some((_, [ride, ..])) = table.split_at_mut_checked(kind.id().number() as usize) {
                edit.apply(ride);
            }
            kinds = tail;
        }
        edits = rest;
    }
    table
};
