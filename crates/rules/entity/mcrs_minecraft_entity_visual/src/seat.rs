use glam::DVec3;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_entity_kind::{AgeScale, EntitySize};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_numeric as numeric;
use mcrs_minecraft_pose::{Dimensions, Pose, Scaling};
use mcrs_minecraft_trig::{Sine, radians_from_degrees};

use crate::placement::Placement;
use crate::synced_data::{BodyData, SyncedData};
use crate::walk::Walk;

use EntityType as T;

const HORSE_STANDING: u8 = 0x20;
const POLAR_BEAR_STAND_TICKS: u8 = 6;
const SHULKER_PEEK_UNIT: f32 = 0.01;
const SHULKER_PEEK_STEP: f32 = 0.05;
const SNIFFER_DIGGING_HEIGHT: f32 = 1.75 - 0.4;
const SNIFFER_DIGGING_EYE_HEIGHT: f32 = 0.81;
const CAMEL_SITTING_DROP: f32 = 1.43;
const CAMEL_BABY_SITTING_HEIGHT: f32 = 0.425;
const CAMEL_SITTING_EYE_HEIGHT: f32 = 0.845;
const CAMEL_BABY_SITTING_EYE_HEIGHT: f32 = 0.41;
const BURIED_WARDEN_HEIGHT: f32 = 1.0;
const INTERACTION_EYE_FACTOR: f32 = 0.85;
const HUMANOID_VEHICLE: f64 = 0.6;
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
pub struct BodyTicks {
    pub stand: f32,
    pub previous_stand: f32,
    pub stand_ticks: u8,
    pub previous_stand_ticks: u8,
    pub peek: f32,
}

impl BodyTicks {
    pub fn advance(&mut self, body: &BodyData) {
        match *body {
            BodyData::HorseFlags(flags) => {
                let u = self.stand;
                self.previous_stand = u;
                self.stand = if flags & HORSE_STANDING != 0 {
                    (u + ((1.0 - u) * 0.4 + 0.05)).min(1.0)
                } else {
                    (u + ((0.8 * u * u * u - u) * 0.6 - 0.05)).max(0.0)
                };
            }
            BodyData::Standing(standing) => {
                self.previous_stand_ticks = self.stand_ticks;
                self.stand_ticks = if standing {
                    self.stand_ticks
                        .saturating_add(1)
                        .min(POLAR_BEAR_STAND_TICKS)
                } else {
                    self.stand_ticks.saturating_sub(1)
                };
            }
            BodyData::Shulker { peek, .. } => {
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
pub struct SeatBody<'a> {
    pub kind: EntityType,
    pub data: &'a SyncedData,
    pub ticks: BodyTicks,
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
    pub fn of(vehicle: SeatBody<'_>, at: &Placement, game_time: i64) -> Self {
        let ride = ride(vehicle.kind);
        let shape = shape(vehicle, ride);
        let data = vehicle.data;
        let sc = if data.baby {
            data.scale as f32 * AgeScale::of(vehicle.kind).0
        } else {
            data.scale as f32
        };
        let rule = match (ride.own, data.body) {
            (Own::Boat { chest }, _) => Rule::Boat {
                seat: EntitySize::of(vehicle.kind).height / 3.0,
                chest,
            },
            (Own::Raft { chest }, _) => Rule::Boat {
                seat: EntitySize::of(vehicle.kind).height * RAFT_SEAT,
                chest,
            },
            (Own::Minecart, _) => Rule::Minecart,
            (Own::Camel, BodyData::LastPoseTick(last_pose_tick)) => Rule::Camel(Camel {
                sc,
                height: shape.height,
                baby: data.baby,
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
            (Own::Cube, BodyData::Size(size)) => Rule::Cube {
                seat: f64::from(shape.height) - CUBE_SEAT_DROP * f64::from(size) * f64::from(sc),
            },
            _ => Rule::Points,
        };
        Self {
            position: at.position,
            yaw: at.yaw,
            shape,
            rule,
        }
    }

    #[must_use]
    pub fn position(&self, passenger: SeatBody<'_>, slot: SeatSlot) -> DVec3 {
        let rider = ride(passenger.kind);
        let point = self.point(slot, rider);
        let below = match rider.spider {
            Some(lift) => {
                let own = shape(passenger, rider);
                if self.shape.width <= own.width {
                    DVec3::new(0.0, lift * f64::from(passenger.data.scale as f32), 0.0)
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

    fn point(self, point: DVec3) -> DVec3 {
        DVec3::new(
            point.x * f64::from(self.width),
            point.y * f64::from(self.height),
            point.z * f64::from(self.width),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct EntityBox {
    base: Dimensions,
    state: Factor,
    scale: Factor,
}

impl EntityBox {
    pub(crate) fn of(kind: EntityType, data: &SyncedData, ticks: BodyTicks) -> Self {
        if data.pose == Pose::Sleeping {
            return Self::fixed(Pose::Sleeping.player_dimensions());
        }
        if buried_warden(kind, data.pose) {
            let width = EntitySize::of(kind).width;
            return Self::fixed(Dimensions::fixed(width, BURIED_WARDEN_HEIGHT));
        }
        let scale = Factor::both(data.scale as f32);
        if matches!(kind, EntityType::Player | EntityType::Mannequin) {
            let base = data.pose.player_dimensions();
            return match base.scaling {
                Scaling::Fixed => Self::fixed(base),
                Scaling::Scalable => Self {
                    base,
                    state: Factor::ONE,
                    scale,
                },
            };
        }
        match data.body {
            BodyData::Interaction { width, height, .. } => {
                let point = data.body.interaction_point_height().unwrap_or(0.0);
                return Self::fixed(
                    Dimensions::fixed(width, height)
                        .with_eye_height(INTERACTION_EYE_FACTOR * point),
                );
            }
            BodyData::Marker(true) => return Self::fixed(Dimensions::fixed(0.0, 0.0)),
            _ => {}
        }
        let size = if data.baby {
            EntitySize::baby_of(kind)
        } else {
            EntitySize::of(kind)
        };
        let base = Dimensions::scalable(size.width, size.height).with_eye_height(size.eye_height);
        let base = match (kind, data.body) {
            (EntityType::Camel | EntityType::CamelHusk, _) if data.pose == Pose::Sitting => {
                let (height, eye_height) = if data.baby {
                    (CAMEL_BABY_SITTING_HEIGHT, CAMEL_BABY_SITTING_EYE_HEIGHT)
                } else {
                    (size.height - CAMEL_SITTING_DROP, CAMEL_SITTING_EYE_HEIGHT)
                };
                Dimensions {
                    height,
                    eye_height,
                    ..base
                }
            }
            (EntityType::Sniffer, BodyData::Digging(true)) => {
                let age = if data.baby { AgeScale::of(kind).0 } else { 1.0 };
                Dimensions {
                    height: SNIFFER_DIGGING_HEIGHT * age,
                    eye_height: SNIFFER_DIGGING_EYE_HEIGHT * age,
                    ..base
                }
            }
            _ => base,
        };
        Self {
            base,
            state: state_factor(kind, data, ticks),
            scale,
        }
    }

    pub(crate) fn dimensions(self) -> Dimensions {
        [self.state, self.scale]
            .iter()
            .fold(self.base, |dimensions, factor| Dimensions {
                width: dimensions.width * factor.width,
                height: dimensions.height * factor.height,
                eye_height: dimensions.eye_height * factor.height,
                ..dimensions
            })
    }

    fn fixed(base: Dimensions) -> Self {
        Self {
            base,
            state: Factor::ONE,
            scale: Factor::ONE,
        }
    }
}

fn buried_warden(kind: EntityType, pose: Pose) -> bool {
    kind == EntityType::Warden && matches!(pose, Pose::Digging | Pose::Emerging)
}

fn state_factor(kind: EntityType, data: &SyncedData, ticks: BodyTicks) -> Factor {
    match (kind, data.body) {
        (EntityType::Goat, _) if data.pose == Pose::LongJumping => Factor::both(0.7),
        (EntityType::Phantom, BodyData::Size(size)) => Factor::both(1.0 + 0.15 * size as f32),
        (EntityType::Pufferfish, BodyData::PuffState(state)) => Factor::both(match state {
            0 => 0.5,
            1 => 0.7,
            _ => 1.0,
        }),
        (EntityType::Salmon, BodyData::SizeType(size)) => Factor::both(match size.clamp(0, 2) {
            0 => 0.5,
            2 => 1.5,
            _ => 1.0,
        }),
        (
            EntityType::Slime | EntityType::MagmaCube | EntityType::SulfurCube,
            BodyData::Size(size),
        ) => Factor::both(size as f32),
        (
            EntityType::Shulker,
            BodyData::Shulker {
                attach_face: Direction::Down,
                ..
            },
        ) => Factor {
            width: 1.0,
            height: 1.0 + ticks.peek,
        },
        (EntityType::PolarBear, _) => Factor {
            width: 1.0,
            height: 1.0 + f32::from(ticks.stand_ticks) / 6.0,
        },
        _ => Factor::ONE,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Points {
    List(&'static [DVec3]),
    One(DVec3),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Shape {
    width: f32,
    height: f32,
    passengers: Points,
    vehicle: DVec3,
    factors: [Factor; 3],
}

impl Shape {
    fn new(
        size: (f32, f32),
        passengers: Points,
        vehicle: f64,
        age: Factor,
        factors: [Factor; 2],
    ) -> Self {
        let (width, height) = factors.iter().fold(size, |(width, height), factor| {
            (width * factor.width, height * factor.height)
        });
        let [state, scale] = factors;
        Self {
            width,
            height,
            passengers,
            vehicle: DVec3::new(0.0, vehicle, 0.0),
            factors: [age, state, scale],
        }
    }

    fn fixed(width: f32, height: f32, passenger: f64) -> Self {
        Self::new(
            (width, height),
            Points::One(DVec3::new(0.0, passenger, 0.0)),
            0.0,
            Factor::ONE,
            [Factor::ONE; 2],
        )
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

fn shape(body: SeatBody<'_>, ride: Ride) -> Shape {
    let data = body.data;
    let entity_box = EntityBox::of(body.kind, data, body.ticks);
    let factors = [entity_box.state, entity_box.scale];
    let size = (entity_box.base.width, entity_box.base.height);
    if data.pose == Pose::Sleeping || buried_warden(body.kind, data.pose) {
        return Shape::fixed(size.0, size.1, f64::from(size.1));
    }
    let type_size = EntitySize::of(body.kind);
    let age = if data.baby {
        Factor::both(AgeScale::of(body.kind).0)
    } else {
        Factor::ONE
    };
    match (body.kind, data.body) {
        (EntityType::Player | EntityType::Mannequin, _) => {
            let vehicle = match data.pose {
                Pose::FallFlying
                | Pose::Swimming
                | Pose::SpinAttack
                | Pose::Sleeping
                | Pose::Dying => 0.0,
                _ => HUMANOID_VEHICLE,
            };
            return Shape::new(
                size,
                Points::One(DVec3::new(0.0, f64::from(size.1), 0.0)),
                vehicle,
                Factor::ONE,
                factors,
            );
        }
        (EntityType::Interaction, BodyData::Interaction { .. }) => {
            let point = data.body.interaction_point_height().unwrap_or(0.0);
            return Shape::fixed(size.0, size.1, f64::from(point));
        }
        (EntityType::ArmorStand, BodyData::Marker(true)) => {
            return Shape::fixed(size.0, size.1, 0.0);
        }
        (EntityType::Camel | EntityType::CamelHusk, _) => {
            return Shape::new(size, Points::One(DVec3::ZERO), 0.0, Factor::ONE, factors);
        }
        (EntityType::Sniffer, BodyData::Digging(true)) => {
            return Shape::new(
                size,
                Points::One(DVec3::new(0.0, f64::from(SNIFFER_DIGGING_HEIGHT), 0.0)),
                0.0,
                age,
                factors,
            );
        }
        _ => {}
    }
    match ride.baby {
        Some(baby) if data.baby => Shape::new(
            size,
            Points::One(baby.passenger),
            baby.vehicle,
            Factor::ONE,
            factors,
        ),
        _ => {
            let passengers = if ride.passengers.is_empty() {
                Points::One(DVec3::new(0.0, f64::from(type_size.height), 0.0))
            } else {
                Points::List(ride.passengers)
            };
            Shape::new(size, passengers, ride.vehicle, age, factors)
        }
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
struct BabyPoints {
    passenger: DVec3,
    vehicle: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Ride {
    passengers: &'static [DVec3],
    vehicle: f64,
    baby: Option<BabyPoints>,
    own: Own,
    animal: bool,
    sits_low: bool,
    spider: Option<f64>,
}

const DEFAULT_RIDE: Ride = Ride {
    passengers: &[],
    vehicle: 0.0,
    baby: None,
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

pub(crate) fn is_boat_or_minecart(kind: EntityType) -> bool {
    matches!(
        ride(kind).own,
        Own::Boat { .. } | Own::Raft { .. } | Own::Minecart
    )
}

#[derive(Clone, Copy)]
enum Edit {
    Passengers(&'static [DVec3]),
    Vehicle(f64),
    Baby(BabyPoints),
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
            Self::Baby(baby) => ride.baby = Some(baby),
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

const fn baby(passenger: DVec3) -> Edit {
    Edit::Baby(BabyPoints {
        passenger,
        vehicle: 0.0,
    })
}

const fn zombie_baby(vehicle: f32) -> Edit {
    Edit::Baby(BabyPoints {
        passenger: up(f(0.98)),
        vehicle: f(vehicle),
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
    (&[T::Pig], baby(up(f(0.5)))),
    (&[T::Nautilus], baby(up(f(0.5)))),
    (&[T::Squid, T::GlowSquid], baby(up(f(0.5)))),
    (&[T::Cow, T::Mooshroom], baby(up(f(0.75)))),
    (&[T::Sheep], baby(up(f(0.5625)))),
    (&[T::Panda], baby(up(f(0.5625)))),
    (&[T::Chicken], baby(up(f(0.375)))),
    (&[T::Fox], baby(up(f(0.375)))),
    (&[T::Goat], baby(up(f(0.531_25)))),
    (&[T::Wolf], baby(up(f(0.4375)))),
    (&[T::Ocelot, T::Cat], baby(up(f(0.3125)))),
    (&[T::Dolphin], baby(up(f(0.3125)))),
    (&[T::PolarBear], baby(up(f(0.625)))),
    (&[T::Axolotl], baby(up(f(0.1875)))),
    (&[T::Hoglin, T::Zoglin], baby(up(f(0.875)))),
    (&[T::Strider], baby(up(f(0.656_25)))),
    (&[T::Rabbit], baby(up(f(0.4)))),
    (&[T::Villager], baby(up(f(0.98)))),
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
        baby(times(DVec3::new(0.0, f(0.4), f(-0.25)), 0.3)),
    ),
    (&[T::Horse], baby(times(up(f(1.6 - 0.125)), 0.7))),
    (
        &[T::ZombieHorse, T::SkeletonHorse],
        baby(times(up(f(1.6 - 0.25)), 0.7)),
    ),
    (
        &[T::Llama, T::TraderLlama],
        baby(times(DVec3::new(0.0, f(1.87 - 0.25), f(-0.3)), 0.5)),
    ),
    (
        &[T::Donkey],
        baby(times(DVec3::new(0.0, f(1.531_25), f(-0.3125)), 0.5)),
    ),
    (
        &[T::Mule],
        baby(times(DVec3::new(0.0, f(1.6 + 0.031_25), f(-0.3125)), 0.5)),
    ),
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

const RIDES: [Ride; EntityType::ALL.len()] = {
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
