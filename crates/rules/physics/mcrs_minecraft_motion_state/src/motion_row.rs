use crate::Category;
use crate::ClimbRule;
use crate::Pushable;
use crate::StuckIgnore;
use crate::TravelGate;
use mcrs_minecraft_collision_query::PushTargets;
use mcrs_minecraft_collision_shape::InsideEffect;
use mcrs_minecraft_entity_kind::{EntitySize, HeadLimits, is_living};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_pose::Dimensions;

const LIFETIME: u32 = 6000;
const WATER_DRAG: f32 = 0.8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionRow {
    pub category: Category,
    pub dimensions: Dimensions,
    pub gravity: f64,
    pub stuck_ignore: StuckIgnore,
    pub powder_snow_needs_inside: bool,
    pub powder_snow_solid: bool,
    pub block_bounce_factor: f32,
    pub travel_gate: TravelGate,
    pub pushable: Pushable,
    pub push_targets: PushTargets,
    pub climb: ClimbRule,
    pub water_drag: f32,
    pub pushed_by_current: bool,
    pub lifetime: Option<u32>,
    pub head_yaw_limit: Option<f32>,
}

impl MotionRow {
    fn living(category: Category, dimensions: Dimensions) -> Self {
        Self {
            category,
            dimensions,
            gravity: 0.08,
            stuck_ignore: StuckIgnore::None,
            powder_snow_needs_inside: true,
            powder_snow_solid: false,
            block_bounce_factor: 1.0,
            travel_gate: TravelGate::Saved,
            pushable: Pushable::Living,
            push_targets: PushTargets::Each,
            climb: ClimbRule::Block,
            water_drag: WATER_DRAG,
            pushed_by_current: true,
            lifetime: None,
            head_yaw_limit: None,
        }
    }

    fn other(category: Category, dimensions: Dimensions, gravity: f64) -> Self {
        Self {
            category,
            dimensions,
            gravity,
            stuck_ignore: StuckIgnore::One(InsideEffect::SweetBerryBush),
            powder_snow_needs_inside: false,
            powder_snow_solid: false,
            block_bounce_factor: 0.8,
            travel_gate: TravelGate::Saved,
            pushable: Pushable::Never,
            push_targets: PushTargets::None,
            climb: ClimbRule::Block,
            water_drag: WATER_DRAG,
            pushed_by_current: true,
            lifetime: None,
            head_yaw_limit: None,
        }
    }

    fn item(dimensions: Dimensions) -> Self {
        Self::other(Category::Item, dimensions, 0.04)
    }

    fn falling_block(dimensions: Dimensions) -> Self {
        Self {
            powder_snow_solid: true,
            ..Self::other(Category::FallingBlock, dimensions, 0.04)
        }
    }

    fn primed_tnt(dimensions: Dimensions) -> Self {
        Self::other(Category::PrimedTnt, dimensions, 0.04)
    }

    fn experience_orb(dimensions: Dimensions) -> Self {
        Self {
            lifetime: Some(LIFETIME),
            ..Self::other(Category::ExperienceOrb, dimensions, 0.03)
        }
    }
}

#[must_use]
pub fn motion_row(entity_type: EntityType) -> Option<MotionRow> {
    let size = EntitySize::of(entity_type);
    let dimensions = Dimensions::scalable(size.width, size.height).with_eye_height(size.eye_height);
    let row = match entity_type {
        EntityType::Player => return None,
        EntityType::Item => MotionRow::item(dimensions),
        EntityType::FallingBlock => MotionRow::falling_block(dimensions),
        EntityType::Tnt => MotionRow::primed_tnt(dimensions),
        EntityType::ExperienceOrb => MotionRow::experience_orb(dimensions),
        _ if is_living(entity_type) => MotionRow {
            stuck_ignore: living_stuck_ignore(entity_type),
            travel_gate: living_travel_gate(entity_type),
            pushable: living_pushable(entity_type),
            push_targets: living_push_targets(entity_type),
            climb: living_climb(entity_type),
            water_drag: living_water_drag(entity_type),
            pushed_by_current: living_pushed_by_current(entity_type),
            head_yaw_limit: HeadLimits::of(entity_type).map(|limits| limits.head_yaw_limit),
            ..MotionRow::living(Category::Walker, dimensions)
        },
        _ => return None,
    };
    Some(row)
}

#[must_use]
pub fn moves_as_living(entity_type: EntityType) -> bool {
    motion_row(entity_type).is_some_and(|row| row.category.is_living())
}

fn living_stuck_ignore(entity_type: EntityType) -> StuckIgnore {
    match entity_type {
        EntityType::Wither => StuckIgnore::Every,
        EntityType::Spider | EntityType::CaveSpider => StuckIgnore::One(InsideEffect::Cobweb),
        EntityType::Frostbite => StuckIgnore::One(InsideEffect::PowderSnow),
        EntityType::Fox | EntityType::Bee => StuckIgnore::One(InsideEffect::SweetBerryBush),
        _ => StuckIgnore::None,
    }
}

fn living_travel_gate(entity_type: EntityType) -> TravelGate {
    match entity_type {
        EntityType::ArmorStand => TravelGate::MarkerOrNoGravity,
        _ => TravelGate::Saved,
    }
}

fn living_pushable(entity_type: EntityType) -> Pushable {
    match entity_type {
        EntityType::ArmorStand | EntityType::Bat => Pushable::Never,
        EntityType::Parrot => Pushable::Always,
        _ => Pushable::Living,
    }
}

fn living_push_targets(entity_type: EntityType) -> PushTargets {
    match entity_type {
        EntityType::ArmorStand | EntityType::Bat => PushTargets::None,
        EntityType::Parrot => PushTargets::NotPlayers,
        _ => PushTargets::Each,
    }
}

fn living_climb(entity_type: EntityType) -> ClimbRule {
    match entity_type {
        EntityType::Spider | EntityType::CaveSpider => ClimbRule::Wall,
        EntityType::Horse
        | EntityType::Donkey
        | EntityType::Mule
        | EntityType::SkeletonHorse
        | EntityType::ZombieHorse
        | EntityType::Llama
        | EntityType::TraderLlama
        | EntityType::Camel
        | EntityType::CamelHusk
        | EntityType::HappyGhast
        | EntityType::Ghast
        | EntityType::Phantom => ClimbRule::Never,
        _ => ClimbRule::Block,
    }
}

fn living_water_drag(entity_type: EntityType) -> f32 {
    match entity_type {
        EntityType::PolarBear => 0.98,
        EntityType::SkeletonHorse => 0.96,
        _ => WATER_DRAG,
    }
}

fn living_pushed_by_current(entity_type: EntityType) -> bool {
    !matches!(
        entity_type,
        EntityType::Cod
            | EntityType::Salmon
            | EntityType::Pufferfish
            | EntityType::TropicalFish
            | EntityType::Tadpole
            | EntityType::Squid
            | EntityType::GlowSquid
            | EntityType::Dolphin
            | EntityType::Nautilus
            | EntityType::ZombieNautilus
            | EntityType::Axolotl
            | EntityType::Frog
            | EntityType::Turtle
    )
}
