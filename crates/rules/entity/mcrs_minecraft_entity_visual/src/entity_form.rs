#[cfg(feature = "bevy")]
use bevy_ecs::query::{Changed, Or};
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_entity_kind::{BabyScale, EntitySize, has_kind};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::{Baby, EntityScale};
use mcrs_minecraft_pose::{Dimensions, Pose};

const INTERACTION_EYE_FACTOR: f32 = 0.85;
const BURIED_WARDEN_HEIGHT: f32 = 1.0;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[cfg_attr(feature = "bevy", component(immutable))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KindData {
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
    pub const fn initial(kind: EntityType) -> Option<Self> {
        Some(match kind {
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
            _ => return None,
        })
    }
}

pub type EntityFormQuery = EntityFormRow<'static>;

pub type EntityFormRow<'a> = (
    Option<&'a Pose>,
    Option<&'a Baby>,
    Option<&'a EntityScale>,
    Option<&'a KindData>,
);

#[cfg(feature = "bevy")]
pub type EntityFormChanged = Or<(
    Changed<Pose>,
    Changed<Baby>,
    Changed<EntityScale>,
    Changed<KindData>,
)>;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EntityForm {
    pub pose: Pose,
    pub baby: Baby,
    pub scale: EntityScale,
    pub kind_data: Option<KindData>,
}

impl From<EntityFormRow<'_>> for EntityForm {
    fn from((pose, baby, scale, kind_data): EntityFormRow<'_>) -> Self {
        Self {
            pose: pose.copied().unwrap_or_default(),
            baby: baby.copied().unwrap_or_default(),
            scale: scale.copied().unwrap_or_default(),
            kind_data: kind_data.copied(),
        }
    }
}

impl EntityForm {
    #[must_use]
    pub fn dimensions(self, kind: EntityType) -> Option<Dimensions> {
        match self.kind_data {
            Some(KindData::Marker(true)) => return Some(Dimensions::fixed(0.0, 0.0)),
            Some(KindData::Interaction { width, height, .. }) => {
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
            let scale = if self.baby.0 {
                BabyScale::of(kind).0
            } else {
                1.0
            };
            Dimensions::scalable(size.width * scale, size.height * scale)
                .with_eye_height(size.eye_height * scale)
        } else {
            return None;
        };
        Some(dimensions.scaled(self.scale.0 as f32))
    }

    #[must_use]
    pub fn eye_height(self, kind: EntityType) -> f64 {
        if let Some(height) = self.interaction_point_height() {
            return f64::from(INTERACTION_EYE_FACTOR * height);
        }
        self.dimensions(kind)
            .map_or(0.0, |dimensions| f64::from(dimensions.eye_height))
    }

    #[must_use]
    pub fn box_height(self, kind: EntityType) -> f64 {
        self.dimensions(kind)
            .map_or(0.0, |dimensions| f64::from(dimensions.height))
    }

    fn interaction_point_height(self) -> Option<f32> {
        match self.kind_data {
            Some(KindData::Interaction {
                height,
                size_received,
                ..
            }) => Some(if size_received { height } else { 0.0 }),
            _ => None,
        }
    }
}

pub(crate) fn buried_warden(kind: EntityType, pose: Pose) -> Option<Dimensions> {
    (kind == EntityType::Warden && matches!(pose, Pose::Digging | Pose::Emerging))
        .then(|| Dimensions::fixed(EntitySize::of(kind).width, BURIED_WARDEN_HEIGHT))
}
