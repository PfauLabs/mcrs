use glam::DVec3;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::KeyedStream;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::Candidate;
use crate::CandidateState;

const DEATH_NOTICE_REACH: f64 = 32.0;
const DEATH_NOTICE_HEIGHT_REACH: f64 = 10.0;

fn death_notice_area(feet: DVec3) -> Aabb {
    let reach = DVec3::new(
        DEATH_NOTICE_REACH,
        DEATH_NOTICE_HEIGHT_REACH,
        DEATH_NOTICE_REACH,
    );
    Aabb::new(feet, feet + DVec3::ONE).inflate(reach)
}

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AngryAt {
    Nobody,
    One(EntityUuid),
    AnyPlayer,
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
    pub fn angry_at(&self, universal_anger: bool, game_time: u64) -> AngryAt {
        match self.target {
            Some(target) => AngryAt::One(target),
            None if universal_anger && self.is_angry(game_time) => AngryAt::AnyPlayer,
            None => AngryAt::Nobody,
        }
    }

    #[must_use]
    pub fn at_every_player(game_time: u64, duration: AngerDuration, stream: &KeyedStream) -> Self {
        Self {
            end_time: Some(game_time.saturating_add(duration.draw(stream))),
            target: None,
        }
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
                    && death_notice_area(angry_at.position).intersects(&senses.bounds)
            } else {
                senses.attack_target.is_none()
            };
            !angry_at.state.contains(CandidateState::ALIVE) && ends_anger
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
                && (angry_at.state.contains(CandidateState::INVULNERABLE)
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
