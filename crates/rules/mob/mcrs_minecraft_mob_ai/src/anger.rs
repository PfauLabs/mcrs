use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::KeyedStream;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::Candidate;
use crate::TargetFlags;
use crate::alert_box;

const DEATH_NOTICE_REACH: f64 = 32.0;

#[cfg_attr(
    feature = "bevy",
    derive(bevy_ecs::component::Component),
    component(immutable)
)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Anger {
    pub end_time: Option<u64>,
    pub target: Option<EntityUuid>,
}

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AngerDuration {
    pub shortest: u32,
    pub longest: u32,
}

impl AngerDuration {
    fn draw(self, stream: &KeyedStream) -> u64 {
        let count = self.longest.saturating_sub(self.shortest).saturating_add(1);
        u64::from(self.shortest) + u64::from(stream.below(count))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AngerSenses {
    pub bounds: Aabb,
    pub angry_at: Option<Candidate>,
    pub attack_target: Option<EntityUuid>,
    pub forgive_dead_players: bool,
    pub difficulty: Difficulty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AngerUpdate {
    Keep,
    Stop,
}

impl Anger {
    fn is_angry(&self, game_time: u64) -> bool {
        self.end_time.is_some_and(|end| end > game_time)
    }

    #[must_use]
    pub fn update(
        &mut self,
        game_time: u64,
        senses: AngerSenses,
        duration: AngerDuration,
        stream: &KeyedStream,
    ) -> AngerUpdate {
        let before = self.target;
        let dead = senses.angry_at.is_some_and(|angry_at| {
            let ends_anger = if angry_at.kind == EntityType::Player {
                senses.forgive_dead_players
                    && alert_box(angry_at.position, DEATH_NOTICE_REACH).intersects(&senses.bounds)
            } else {
                senses.attack_target.is_none()
            };
            !angry_at.flags.contains(TargetFlags::ALIVE) && ends_anger
        });
        if dead {
            return self.stop();
        }
        if let Some(target) = senses.attack_target {
            self.target = Some(target);
            self.end_time = Some(game_time.saturating_add(duration.draw(stream)));
        }
        let calmed =
            before.is_some() && !self.is_angry(game_time) && senses.attack_target.is_none();
        let forgiven = senses.angry_at.is_some_and(|angry_at| {
            angry_at.kind == EntityType::Player
                && (angry_at.flags.contains(TargetFlags::INVULNERABLE)
                    || senses.difficulty == Difficulty::Peaceful)
        });
        if calmed || forgiven {
            return self.stop();
        }
        AngerUpdate::Keep
    }

    fn stop(&mut self) -> AngerUpdate {
        *self = Self::default();
        AngerUpdate::Stop
    }
}
