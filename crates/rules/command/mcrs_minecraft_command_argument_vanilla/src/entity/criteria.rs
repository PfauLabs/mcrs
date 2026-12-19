use glam::DVec3;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_selector::Criteria;
use mcrs_minecraft_selector::NumericRange;
use mcrs_minecraft_trig::wrap_degrees;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntityBounds {
    pub min: DVec3,
    pub max: DVec3,
}

pub trait Candidate {
    fn uuid(&self) -> Uuid;
    fn name(&self) -> &str;
    fn entity_type(&self) -> EntityType;
    fn position(&self) -> DVec3;
    fn bounding_box(&self) -> EntityBounds;
    fn yaw(&self) -> f32;
    fn pitch(&self) -> f32;
    fn game_mode(&self) -> Option<GameMode>;
    fn experience_level(&self) -> Option<i32>;
    fn alive(&self) -> bool;
    fn has_tag(&self, tag: &str) -> bool;
    fn has_any_tag(&self) -> bool;
    fn team(&self) -> Option<&str>;
    fn dimension(&self) -> usize;

    fn is_player(&self) -> bool {
        self.entity_type() == EntityType::Player
    }
}

fn in_box<C: Candidate>(criteria: &Criteria, candidate: &C, origin: DVec3) -> bool {
    if criteria.size.iter().all(Option::is_none) {
        return true;
    }
    let size = DVec3::from(criteria.size.map(|axis| axis.unwrap_or(0.0)));
    let low = origin + size.min(DVec3::ZERO);
    let high = origin + size.max(DVec3::ZERO) + DVec3::ONE;
    let EntityBounds { min, max } = candidate.bounding_box();
    if min == max {
        let position = candidate.position();
        return position.cmpge(low).all() && position.cmple(high).all();
    }
    min.cmplt(high).all() && max.cmpgt(low).all()
}

pub(crate) fn passes<C: Candidate>(criteria: &Criteria, candidate: &C, origin: DVec3) -> bool {
    if criteria.alive && !candidate.alive() {
        return false;
    }
    if criteria
        .type_limit
        .is_some_and(|limit| candidate.entity_type() != limit)
    {
        return false;
    }
    if let Some(level) = &criteria.level
        && !candidate
            .experience_level()
            .is_some_and(|experience| level.matches(experience))
    {
        return false;
    }
    let pitch = wrap_degrees(candidate.pitch());
    if let Some(NumericRange { min, max }) = criteria.x_rotation {
        let min = min.map(wrap_degrees);
        let max = max.map(wrap_degrees);
        let inside = match (min, max) {
            (Some(min), Some(max)) if min > max => pitch >= min || pitch <= max,
            _ => min.is_none_or(|m| pitch >= m) && max.is_none_or(|m| pitch <= m),
        };
        if !inside {
            return false;
        }
    }
    if let Some(NumericRange { min, max }) = criteria.y_rotation {
        let yaw = candidate.yaw().rem_euclid(360.0);
        let min = min.map_or(0.0, |m| m.rem_euclid(360.0));
        let inside = match max.map(|m| m.rem_euclid(360.0)) {
            None => yaw >= min,
            Some(max) if min <= max => yaw >= min && yaw <= max,
            Some(max) => yaw >= min || yaw <= max,
        };
        if !inside {
            return false;
        }
    }
    in_box(criteria, candidate, origin)
        && criteria
            .distance
            .as_ref()
            .is_none_or(|distance| distance.matches(origin.distance(candidate.position())))
}
