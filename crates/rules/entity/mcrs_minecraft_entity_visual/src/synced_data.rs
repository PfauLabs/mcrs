use mcrs_minecraft_core::Direction;
use mcrs_minecraft_entity_data_key::registry_keys::{FrogVariant, PigVariant};
use mcrs_minecraft_entity_kind::{BabyScale, EntitySize, FireImmune, UpdateInterval, has_kind};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_pose::{Dimensions, Pose};
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::BlockPos;

pub type NameText = mcrs_minecraft_item::Text<Named>;

const INTERACTION_EYE_FACTOR: f32 = 0.85;
const BURIED_WARDEN_HEIGHT: f32 = 1.0;
const ON_FIRE: u8 = 1 << 0;
const CROUCHING: u8 = 1 << 1;
const SPRINTING: u8 = 1 << 3;
const SWIMMING: u8 = 1 << 4;
const INVISIBLE: u8 = 1 << 5;
const FALL_FLYING: u8 = 1 << 7;
const USING_ITEM: u8 = 1 << 0;
const SPIN_ATTACK: u8 = 1 << 2;
const SITTING: u8 = 1 << 0;

pub const UPSIDE_DOWN_NAMES: [&str; 2] = ["Dinnerbone", "Grumm"];

pub const FULLY_FROZEN_TICKS: i32 = 140;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VariantId {
    Pig(Id<PigVariant>),
    Frog(Id<FrogVariant>),
}

impl VariantId {
    #[must_use]
    pub fn number(self) -> u16 {
        match self {
            Self::Pig(id) => id.number(),
            Self::Frog(id) => id.number(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum KindData {
    #[default]
    None,
    Size(i32),
    HorseFlags(u8),
    LastPoseTick(i64),
    Shulker {
        attach_face: Direction,
        peek: u8,
    },
    Standing(bool),
    PuffState(i32),
    SizeType(i32),
    Digging(bool),
    Marker(bool),
    Interaction {
        width: f32,
        height: f32,
        size_received: bool,
    },
    TeleportDuration(i32),
}

impl KindData {
    #[must_use]
    pub const fn initial(kind: EntityType) -> Self {
        match kind {
            EntityType::Phantom => Self::Size(0),
            EntityType::Slime | EntityType::MagmaCube | EntityType::SulfurCube => Self::Size(1),
            EntityType::Horse
            | EntityType::Donkey
            | EntityType::Mule
            | EntityType::SkeletonHorse
            | EntityType::ZombieHorse => Self::HorseFlags(0),
            EntityType::Camel | EntityType::CamelHusk => Self::LastPoseTick(0),
            EntityType::Shulker => Self::Shulker {
                attach_face: Direction::Down,
                peek: 0,
            },
            EntityType::PolarBear => Self::Standing(false),
            EntityType::Pufferfish => Self::PuffState(0),
            EntityType::Salmon => Self::SizeType(1),
            EntityType::Sniffer => Self::Digging(false),
            EntityType::ArmorStand => Self::Marker(false),
            EntityType::Interaction => Self::Interaction {
                width: 1.0,
                height: 1.0,
                size_received: false,
            },
            EntityType::TextDisplay | EntityType::BlockDisplay | EntityType::ItemDisplay => {
                Self::TeleportDuration(0)
            }
            _ => Self::None,
        }
    }

    #[must_use]
    pub(crate) fn interaction_point_height(self) -> Option<f32> {
        match self {
            Self::Interaction {
                height,
                size_received,
                ..
            } => Some(if size_received { height } else { 0.0 }),
            _ => None,
        }
    }
}

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Debug, PartialEq)]
pub struct SyncedData {
    pub shared_flags: u8,
    pub upside_down: bool,
    pub custom_name: Option<NameText>,
    pub name_visible: bool,
    pub pose: Pose,
    pub ticks_frozen: i32,
    pub living_flags: u8,
    pub health: f32,
    pub sleeping_position: Option<BlockPos>,
    pub mob_flags: u8,
    pub baby: bool,
    pub age_locked: bool,
    pub tame_flags: u8,
    pub variant: Option<VariantId>,
    pub scale: f64,
    pub kind_data: KindData,
}

impl Default for SyncedData {
    fn default() -> Self {
        Self {
            shared_flags: 0,
            upside_down: false,
            custom_name: None,
            name_visible: false,
            pose: Pose::Standing,
            ticks_frozen: 0,
            living_flags: 0,
            health: 1.0,
            sleeping_position: None,
            mob_flags: 0,
            baby: false,
            age_locked: false,
            tame_flags: 0,
            variant: None,
            scale: 1.0,
            kind_data: KindData::None,
        }
    }
}

impl SyncedData {
    #[must_use]
    pub fn interpolation_length(&self, kind: EntityType) -> u32 {
        if let KindData::TeleportDuration(ticks) = self.kind_data {
            return ticks.max(0).cast_unsigned();
        }
        if kind == EntityType::Interaction {
            return 0;
        }
        match UpdateInterval::of(kind) {
            UpdateInterval::Ticks(ticks) => ticks.get(),
            UpdateInterval::Never => 0,
        }
    }

    #[must_use]
    pub fn dimensions(&self, kind: EntityType) -> Option<Dimensions> {
        match self.kind_data {
            KindData::Marker(true) => return Some(Dimensions::fixed(0.0, 0.0)),
            KindData::Interaction { width, height, .. } => {
                return Some(Dimensions::fixed(width, height));
            }
            _ => {}
        }
        let dimensions = if kind == EntityType::Player {
            self.pose.player_dimensions()
        } else if has_kind(kind) {
            let size = EntitySize::of(kind);
            if let Some(buried) = buried_warden(kind, self.pose) {
                return Some(buried);
            }
            let scale = if self.baby {
                BabyScale::of(kind).0
            } else {
                1.0
            };
            Dimensions::scalable(size.width * scale, size.height * scale)
                .with_eye_height(size.eye_height * scale)
        } else {
            return None;
        };
        Some(dimensions.scaled(self.scale as f32))
    }

    #[must_use]
    pub fn eye_height(&self, kind: EntityType) -> f64 {
        if let Some(height) = self.kind_data.interaction_point_height() {
            return f64::from(INTERACTION_EYE_FACTOR * height);
        }
        self.dimensions(kind)
            .map_or(0.0, |dimensions| f64::from(dimensions.eye_height))
    }

    #[must_use]
    pub fn box_height(&self, kind: EntityType) -> f64 {
        self.dimensions(kind)
            .map_or(0.0, |dimensions| f64::from(dimensions.height))
    }

    #[must_use]
    pub fn is_dying(&self) -> bool {
        self.health <= 0.0
    }

    #[must_use]
    pub fn is_on_fire(&self, fire_immune: FireImmune) -> bool {
        self.shared_flags & ON_FIRE != 0 && !fire_immune.0
    }

    #[must_use]
    pub fn is_sneaking(&self) -> bool {
        self.shared_flags & CROUCHING != 0
    }

    #[must_use]
    pub fn is_sprinting(&self) -> bool {
        self.shared_flags & SPRINTING != 0
    }

    #[must_use]
    pub fn is_swimming(&self) -> bool {
        self.shared_flags & SWIMMING != 0
    }

    #[must_use]
    pub fn is_invisible(&self) -> bool {
        self.shared_flags & INVISIBLE != 0
    }

    #[must_use]
    pub fn is_fall_flying(&self) -> bool {
        self.shared_flags & FALL_FLYING != 0
    }

    #[must_use]
    pub fn is_using_item(&self) -> bool {
        self.living_flags & USING_ITEM != 0
    }

    #[must_use]
    pub fn is_spin_attacking(&self) -> bool {
        self.living_flags & SPIN_ATTACK != 0
    }

    #[must_use]
    pub fn is_sitting(&self) -> bool {
        self.tame_flags & SITTING != 0
    }

    #[must_use]
    pub fn is_fully_frozen(&self) -> bool {
        self.ticks_frozen >= FULLY_FROZEN_TICKS
    }
}

pub(crate) fn buried_warden(kind: EntityType, pose: Pose) -> Option<Dimensions> {
    (kind == EntityType::Warden && matches!(pose, Pose::Digging | Pose::Emerging))
        .then(|| Dimensions::fixed(EntitySize::of(kind).width, BURIED_WARDEN_HEIGHT))
}
