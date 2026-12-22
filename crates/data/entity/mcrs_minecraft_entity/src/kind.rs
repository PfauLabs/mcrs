use bevy_ecs::component::Component;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::baby_scale::BabyScale;
use crate::client_motion::ClientMotion;
use crate::entity_size::EntitySize;
use crate::fire_immune::FireImmune;
use crate::life::{HeadLimits, LivingKind, Tame};
use crate::tracking::{TrackingRange, TracksVelocity, UpdateInterval};
use crate::walk_target_factor::WalkTargetFactor;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(
    EntityType = EntityType::Pig,
    EntitySize = EntitySize::of(EntityType::Pig),
    TrackingRange = TrackingRange::of(EntityType::Pig),
    UpdateInterval = UpdateInterval::of(EntityType::Pig),
    TracksVelocity = TracksVelocity::of(EntityType::Pig),
    ClientMotion = ClientMotion::of(EntityType::Pig),
    FireImmune = FireImmune::of(EntityType::Pig),
    BabyScale = BabyScale::of(EntityType::Pig),
    WalkTargetFactor = WalkTargetFactor::of(EntityType::Pig),
    LivingKind,
    HeadLimits
)]
pub struct Pig;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(
    EntityType = EntityType::Cow,
    EntitySize = EntitySize::of(EntityType::Cow),
    TrackingRange = TrackingRange::of(EntityType::Cow),
    UpdateInterval = UpdateInterval::of(EntityType::Cow),
    TracksVelocity = TracksVelocity::of(EntityType::Cow),
    ClientMotion = ClientMotion::of(EntityType::Cow),
    FireImmune = FireImmune::of(EntityType::Cow),
    BabyScale = BabyScale::of(EntityType::Cow),
    WalkTargetFactor = WalkTargetFactor::of(EntityType::Cow),
    LivingKind,
    HeadLimits
)]
pub struct Cow;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(
    EntityType = EntityType::Sheep,
    EntitySize = EntitySize::of(EntityType::Sheep),
    TrackingRange = TrackingRange::of(EntityType::Sheep),
    UpdateInterval = UpdateInterval::of(EntityType::Sheep),
    TracksVelocity = TracksVelocity::of(EntityType::Sheep),
    ClientMotion = ClientMotion::of(EntityType::Sheep),
    FireImmune = FireImmune::of(EntityType::Sheep),
    BabyScale = BabyScale::of(EntityType::Sheep),
    WalkTargetFactor = WalkTargetFactor::of(EntityType::Sheep),
    LivingKind,
    HeadLimits
)]
pub struct Sheep;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(
    EntityType = EntityType::Chicken,
    EntitySize = EntitySize::of(EntityType::Chicken),
    TrackingRange = TrackingRange::of(EntityType::Chicken),
    UpdateInterval = UpdateInterval::of(EntityType::Chicken),
    TracksVelocity = TracksVelocity::of(EntityType::Chicken),
    ClientMotion = ClientMotion::of(EntityType::Chicken),
    FireImmune = FireImmune::of(EntityType::Chicken),
    BabyScale = BabyScale::of(EntityType::Chicken),
    WalkTargetFactor = WalkTargetFactor::of(EntityType::Chicken),
    LivingKind,
    HeadLimits
)]
pub struct Chicken;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(
    EntityType = EntityType::Cat,
    EntitySize = EntitySize::of(EntityType::Cat),
    TrackingRange = TrackingRange::of(EntityType::Cat),
    UpdateInterval = UpdateInterval::of(EntityType::Cat),
    TracksVelocity = TracksVelocity::of(EntityType::Cat),
    ClientMotion = ClientMotion::of(EntityType::Cat),
    FireImmune = FireImmune::of(EntityType::Cat),
    BabyScale = BabyScale::of(EntityType::Cat),
    WalkTargetFactor = WalkTargetFactor::of(EntityType::Cat),
    LivingKind,
    Tame,
    HeadLimits
)]
pub struct Cat;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(
    EntityType = EntityType::Wolf,
    EntitySize = EntitySize::of(EntityType::Wolf),
    TrackingRange = TrackingRange::of(EntityType::Wolf),
    UpdateInterval = UpdateInterval::of(EntityType::Wolf),
    TracksVelocity = TracksVelocity::of(EntityType::Wolf),
    ClientMotion = ClientMotion::of(EntityType::Wolf),
    FireImmune = FireImmune::of(EntityType::Wolf),
    BabyScale = BabyScale::of(EntityType::Wolf),
    WalkTargetFactor = WalkTargetFactor::of(EntityType::Wolf),
    LivingKind,
    Tame,
    HeadLimits
)]
pub struct Wolf;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(
    EntityType = EntityType::ZombifiedPiglin,
    EntitySize = EntitySize::of(EntityType::ZombifiedPiglin),
    TrackingRange = TrackingRange::of(EntityType::ZombifiedPiglin),
    UpdateInterval = UpdateInterval::of(EntityType::ZombifiedPiglin),
    TracksVelocity = TracksVelocity::of(EntityType::ZombifiedPiglin),
    ClientMotion = ClientMotion::of(EntityType::ZombifiedPiglin),
    FireImmune = FireImmune::of(EntityType::ZombifiedPiglin),
    BabyScale = BabyScale::of(EntityType::ZombifiedPiglin),
    WalkTargetFactor = WalkTargetFactor::of(EntityType::ZombifiedPiglin),
    LivingKind,
    HeadLimits
)]
pub struct ZombifiedPiglin;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(
    EntityType = EntityType::Warden,
    EntitySize = EntitySize::of(EntityType::Warden),
    TrackingRange = TrackingRange::of(EntityType::Warden),
    UpdateInterval = UpdateInterval::of(EntityType::Warden),
    TracksVelocity = TracksVelocity::of(EntityType::Warden),
    ClientMotion = ClientMotion::of(EntityType::Warden),
    FireImmune = FireImmune::of(EntityType::Warden),
    BabyScale = BabyScale::of(EntityType::Warden),
    WalkTargetFactor = WalkTargetFactor::of(EntityType::Warden),
    LivingKind,
    HeadLimits
)]
pub struct Warden;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(
    EntityType = EntityType::Frog,
    EntitySize = EntitySize::of(EntityType::Frog),
    TrackingRange = TrackingRange::of(EntityType::Frog),
    UpdateInterval = UpdateInterval::of(EntityType::Frog),
    TracksVelocity = TracksVelocity::of(EntityType::Frog),
    ClientMotion = ClientMotion::of(EntityType::Frog),
    FireImmune = FireImmune::of(EntityType::Frog),
    BabyScale = BabyScale::of(EntityType::Frog),
    WalkTargetFactor = WalkTargetFactor::of(EntityType::Frog),
    LivingKind,
    HeadLimits = HeadLimits::FROG
)]
pub struct Frog;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(
    EntityType = EntityType::Player,
    EntitySize = EntitySize::of(EntityType::Player),
    TrackingRange = TrackingRange::of(EntityType::Player),
    UpdateInterval = UpdateInterval::of(EntityType::Player),
    TracksVelocity = TracksVelocity::of(EntityType::Player),
    ClientMotion = ClientMotion::of(EntityType::Player),
    FireImmune = FireImmune::of(EntityType::Player),
    BabyScale = BabyScale::of(EntityType::Player),
    WalkTargetFactor = WalkTargetFactor::of(EntityType::Player),
    LivingKind
)]
pub struct Player;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(
    EntityType = EntityType::Item,
    EntitySize = EntitySize::of(EntityType::Item),
    TrackingRange = TrackingRange::of(EntityType::Item),
    UpdateInterval = UpdateInterval::of(EntityType::Item),
    TracksVelocity = TracksVelocity::of(EntityType::Item),
    ClientMotion = ClientMotion::of(EntityType::Item),
    FireImmune = FireImmune::of(EntityType::Item)
)]
pub struct Item;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(
    EntityType = EntityType::FallingBlock,
    EntitySize = EntitySize::of(EntityType::FallingBlock),
    TrackingRange = TrackingRange::of(EntityType::FallingBlock),
    UpdateInterval = UpdateInterval::of(EntityType::FallingBlock),
    TracksVelocity = TracksVelocity::of(EntityType::FallingBlock),
    ClientMotion = ClientMotion::of(EntityType::FallingBlock),
    FireImmune = FireImmune::of(EntityType::FallingBlock)
)]
pub struct FallingBlock;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(
    EntityType = EntityType::Tnt,
    EntitySize = EntitySize::of(EntityType::Tnt),
    TrackingRange = TrackingRange::of(EntityType::Tnt),
    UpdateInterval = UpdateInterval::of(EntityType::Tnt),
    TracksVelocity = TracksVelocity::of(EntityType::Tnt),
    ClientMotion = ClientMotion::of(EntityType::Tnt),
    FireImmune = FireImmune::of(EntityType::Tnt)
)]
pub struct Tnt;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(
    EntityType = EntityType::ExperienceOrb,
    EntitySize = EntitySize::of(EntityType::ExperienceOrb),
    TrackingRange = TrackingRange::of(EntityType::ExperienceOrb),
    UpdateInterval = UpdateInterval::of(EntityType::ExperienceOrb),
    TracksVelocity = TracksVelocity::of(EntityType::ExperienceOrb),
    ClientMotion = ClientMotion::of(EntityType::ExperienceOrb),
    FireImmune = FireImmune::of(EntityType::ExperienceOrb)
)]
pub struct ExperienceOrb;
