use bevy_ecs::entity::Entity;
use bevy_math::DVec3;
use mcrs_minecraft_command_argument_vanilla::{Candidate, EntityBounds};
use mcrs_minecraft_command_context::{CommandFailure, CommandTargets, PlayerEntry};
use mcrs_minecraft_command_effects::HitVictim;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_engine_damage::HitTarget;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_text::{IntoText, Text};
use mcrs_minecraft_vanilla_command_set::BodyView;

#[derive(Clone, Copy, Debug)]
pub(crate) enum EntityView<'c> {
    Player(&'c PlayerEntry),
    Body {
        view: BodyView<'c>,
        dimension: usize,
    },
}

impl EntityView<'_> {
    pub(crate) fn entity_here(&self) -> Result<Entity, CommandFailure> {
        match self {
            Self::Player(player) => player.entity.ok_or_else(CommandFailure::failed),
            Self::Body { view, .. } => Ok(view.entity),
        }
    }

    pub(crate) fn position(&self) -> DVec3 {
        match self {
            Self::Player(player) => player.transform.translation,
            Self::Body { view, .. } => view.position(),
        }
    }

    pub(crate) fn hit_victim(&self) -> HitVictim {
        match self {
            Self::Player(player) => HitVictim::Player(player.session),
            Self::Body { view, .. } => HitVictim::Body(HitTarget {
                entity: view.entity,
                key: EntityUuid(view.uuid()),
                position: view.position(),
            }),
        }
    }

    pub(crate) fn eye_height(&self) -> f64 {
        match self {
            Self::Player(player) => f64::from(player.dimensions.eye_height),
            Self::Body { view, .. } => f64::from(view.kind.eye_height),
        }
    }

    pub(crate) fn look(&self) -> Look {
        match self {
            Self::Player(player) => player.transform.rotation.into(),
            Self::Body { view, .. } => view.look(),
        }
    }

    pub(crate) fn dimension_label(&self, targets: &CommandTargets, here: Entity) -> Entity {
        match self {
            Self::Player(player) => targets
                .dimensions
                .get(player.dimension)
                .map_or(here, |entry| entry.label),
            Self::Body { .. } => here,
        }
    }

    pub(crate) fn run_as(&self, state: &SourceState) -> SourceState {
        let (player, mob) = match self {
            Self::Player(player) => (Some(player.session), None),
            Self::Body { view, .. } => (None, Some(view.source())),
        };
        SourceState {
            player,
            mob,
            ..*state
        }
    }

    pub(crate) fn display_name(&self) -> Text {
        match self {
            Self::Player(player) => player.name.clone().into_text(),
            Self::Body { view, .. } => view.display_name(),
        }
    }
}

impl Candidate for EntityView<'_> {
    fn uuid(&self) -> Uuid {
        match self {
            Self::Player(player) => player.uuid,
            Self::Body { view, .. } => view.uuid(),
        }
    }

    fn name(&self) -> &str {
        match self {
            Self::Player(player) => &player.name,
            Self::Body { view, .. } => view.custom_name().unwrap_or_default(),
        }
    }

    fn entity_type(&self) -> EntityType {
        match self {
            Self::Player(_) => EntityType::Player,
            Self::Body { view, .. } => view.entity_type(),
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
            Self::Body { view, .. } => (f64::from(view.kind.width), f64::from(view.kind.height)),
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
            Self::Body { .. } => None,
        }
    }

    fn experience_level(&self) -> Option<i32> {
        match self {
            Self::Player(_) => Some(0),
            Self::Body { .. } => None,
        }
    }

    fn alive(&self) -> bool {
        match self {
            Self::Player(player) => player.has_health,
            Self::Body { view, .. } => view.alive(),
        }
    }

    fn has_tag(&self, tag: &str) -> bool {
        match self {
            Self::Player(_) => false,
            Self::Body { view, .. } => view.tags().iter().any(|held| held == tag),
        }
    }

    fn has_any_tag(&self) -> bool {
        match self {
            Self::Player(_) => false,
            Self::Body { view, .. } => !view.tags().is_empty(),
        }
    }

    fn team(&self) -> Option<&str> {
        None
    }

    fn dimension(&self) -> usize {
        match self {
            Self::Player(player) => player.dimension,
            Self::Body { dimension, .. } => *dimension,
        }
    }
}
