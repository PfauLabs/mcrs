use std::borrow::Cow;

use crate::EntitySnapshot;
use bevy_ecs::entity::Entity;
use bevy_math::DVec3;
use mcrs_minecraft_command_argument_vanilla::{Candidate, EntityBounds};
use mcrs_minecraft_command_context::{CommandTargets, PlayerEntry};
use mcrs_minecraft_core::Look;
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_engine_damage::HitTarget;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_text_flatten::{NoHost, plain_text};

#[derive(Clone, Copy, Debug)]
pub enum EntityView<'c> {
    Player(&'c PlayerEntry),
    NonPlayer {
        view: EntitySnapshot<'c>,
        dimension: usize,
    },
}

impl EntityView<'_> {
    pub fn entity(&self) -> Option<Entity> {
        match self {
            Self::Player(player) => player.entity,
            Self::NonPlayer { view, .. } => Some(view.entity),
        }
    }

    pub fn position(&self) -> DVec3 {
        match self {
            Self::Player(player) => player.transform.translation,
            Self::NonPlayer { view, .. } => view.position(),
        }
    }

    pub fn hit_target(&self) -> Option<HitTarget> {
        Some(HitTarget {
            entity: self.entity()?,
            key: EntityUuid(self.uuid()),
            position: self.position(),
        })
    }

    pub fn eye_height(&self) -> f64 {
        match self {
            Self::Player(player) => f64::from(player.dimensions.eye_height),
            Self::NonPlayer { view, .. } => f64::from(view.size.eye_height),
        }
    }

    pub fn look(&self) -> Look {
        match self {
            Self::Player(player) => Look {
                yaw: player.transform.rotation.yaw(),
                pitch: player.transform.rotation.pitch(),
            },
            Self::NonPlayer { view, .. } => view.look(),
        }
    }

    pub fn dimension_label(&self, targets: &CommandTargets, here: Entity) -> Entity {
        match self {
            Self::Player(player) => targets
                .dimensions
                .get(player.dimension)
                .map_or(here, |entry| entry.label),
            Self::NonPlayer { .. } => here,
        }
    }

    pub fn run_as(&self, state: &SourceState) -> SourceState {
        let (player, mob) = match self {
            Self::Player(player) => (Some(player.session), None),
            Self::NonPlayer { view, .. } => (None, Some(view.source())),
        };
        SourceState {
            player,
            mob,
            ..*state
        }
    }

    pub fn display_name(&self) -> Text {
        match self {
            Self::Player(player) => player.display_name(),
            Self::NonPlayer { view, .. } => view.display_name(),
        }
    }
}

impl Candidate for EntityView<'_> {
    fn uuid(&self) -> Uuid {
        match self {
            Self::Player(player) => player.uuid,
            Self::NonPlayer { view, .. } => view.uuid(),
        }
    }

    fn name(&self) -> Cow<'_, str> {
        match self {
            Self::Player(player) => Cow::Borrowed(&player.name),
            Self::NonPlayer { view, .. } => view.custom_name().map_or(Cow::Borrowed(""), |name| {
                Cow::Owned(plain_text(&NoHost, name))
            }),
        }
    }

    fn entity_type(&self) -> EntityType {
        match self {
            Self::Player(_) => EntityType::Player,
            Self::NonPlayer { view, .. } => view.entity_type,
        }
    }

    fn position(&self) -> DVec3 {
        EntityView::position(self)
    }

    fn bounding_box(&self) -> EntityBounds {
        let (width, height) = match self {
            Self::Player(player) => (
                f64::from(player.dimensions.width),
                f64::from(player.dimensions.height),
            ),
            Self::NonPlayer { view, .. } => {
                (f64::from(view.size.width), f64::from(view.size.height))
            }
        };
        let position = EntityView::position(self);
        let half = DVec3::new(width / 2.0, 0.0, width / 2.0);
        EntityBounds {
            min: position - half,
            max: position + half + DVec3::Y * height,
        }
    }

    fn yaw(&self) -> f32 {
        self.look().yaw
    }

    fn pitch(&self) -> f32 {
        self.look().pitch
    }

    fn game_mode(&self) -> Option<GameMode> {
        match self {
            Self::Player(player) => Some(player.mode),
            Self::NonPlayer { .. } => None,
        }
    }

    fn experience_level(&self) -> Option<i32> {
        match self {
            Self::Player(_) => Some(0),
            Self::NonPlayer { .. } => None,
        }
    }

    fn alive(&self) -> bool {
        match self {
            Self::Player(player) => player.has_health,
            Self::NonPlayer { view, .. } => view.alive(),
        }
    }

    fn has_tag(&self, tag: &str) -> bool {
        match self {
            Self::Player(_) => false,
            Self::NonPlayer { view, .. } => view.tags().iter().any(|held| held == tag),
        }
    }

    fn has_any_tag(&self) -> bool {
        match self {
            Self::Player(_) => false,
            Self::NonPlayer { view, .. } => !view.tags().is_empty(),
        }
    }

    fn team(&self) -> Option<&str> {
        None
    }

    fn dimension(&self) -> usize {
        match self {
            Self::Player(player) => player.dimension,
            Self::NonPlayer { dimension, .. } => *dimension,
        }
    }
}
