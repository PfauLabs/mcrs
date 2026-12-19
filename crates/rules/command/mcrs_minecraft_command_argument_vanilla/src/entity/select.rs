use super::criteria::{Candidate, passes};
use super::error::EntityError;
use glam::DVec3;
use mcrs_command_syntax::Span;
use mcrs_minecraft_command::{Lookup, ResourceError, Source};
use mcrs_minecraft_entity_type_key::registry_keys::ENTITY_TYPE;
use mcrs_minecraft_loot::registry_keys::PREDICATE;
use mcrs_minecraft_selector::{ListOption, Order, Selector, SelectorKind, Target};

fn retain_listed<C: Candidate, L: Lookup>(
    selector: &Selector<'_>,
    found: &mut Vec<&C>,
    lookup: &L,
) {
    selector.list_options(|option| {
        found.retain(|candidate| match option {
            ListOption::Name { name, negated } => (name == candidate.name()) != negated,
            ListOption::GameMode { mode, negated } => candidate
                .game_mode()
                .is_some_and(|actual| (actual == mode) != negated),
            ListOption::Team { team, negated } => {
                (candidate.team().unwrap_or_default() == team) != negated
            }
            ListOption::Type {
                entity_type,
                negated,
            } => (candidate.entity_type() == entity_type) != negated,
            ListOption::TypeTag { tag, negated } => {
                lookup.tag_contains(
                    ENTITY_TYPE.location(),
                    tag,
                    candidate.entity_type().location(),
                ) != negated
            }
            ListOption::Tag { tag, negated } => {
                let has = if tag.is_empty() {
                    !candidate.has_any_tag()
                } else {
                    candidate.has_tag(tag)
                };
                has != negated
            }
            ListOption::Scores { empty } | ListOption::Advancements { empty } => empty,
            ListOption::Nbt { negated } => negated,
            ListOption::Predicate { .. } => false,
        });
    });
}

fn missing_predicate<L: Lookup>(selector: &Selector<'_>, lookup: &L) -> Option<Span> {
    let mut missing = None;
    selector.list_options(|option| {
        if let ListOption::Predicate { id, span } = option
            && missing.is_none()
            && !lookup.has_entry(PREDICATE.location(), id)
        {
            missing = Some(span);
        }
    });
    missing
}

pub fn select<'c, C: Candidate, L: Lookup>(
    selector: &Selector<'_>,
    source: &Source<'_, L>,
    source_entity: Option<&'c C>,
    candidates: impl IntoIterator<Item = &'c C>,
    random: &mut impl FnMut(usize) -> usize,
    out: &mut Vec<&'c C>,
) -> Result<(), EntityError> {
    out.clear();
    if matches!(selector.target(), Target::Kind(_)) && !source.level.can_use_selectors() {
        return Err(EntityError::SelectorNotAllowed);
    }
    if let Some(span) = missing_predicate(selector, source.lookup) {
        let registry = PREDICATE.location();
        return Err(EntityError::Resource(ResourceError::ResourceNotFound {
            span,
            registry,
        }));
    }
    let candidates = candidates.into_iter();
    let criteria = selector.criteria();
    let [x, y, z] = criteria.origin;
    let origin = DVec3::new(
        x.unwrap_or(source.position.x),
        y.unwrap_or(source.position.y),
        z.unwrap_or(source.position.z),
    );
    match selector.target() {
        Target::Name(name) => {
            out.extend(candidates.filter(|c| c.is_player()).find(|c| {
                let fold = |c: char| c.to_lowercase();
                name.chars()
                    .flat_map(fold)
                    .eq(c.name().chars().flat_map(fold))
            }));
            return Ok(());
        }
        Target::Uuid(uuid) => {
            out.extend(
                candidates
                    .filter(|c| criteria.includes_entities || c.is_player())
                    .find(|c| c.uuid() == uuid),
            );
            return Ok(());
        }
        Target::Kind(SelectorKind::SelfEntity) => {
            out.extend(source_entity.filter(|entity| {
                (criteria.includes_entities || entity.is_player())
                    && passes(criteria, *entity, origin)
            }));
            retain_listed(selector, out, source.lookup);
            return Ok(());
        }
        Target::Kind(_) => {}
    }
    out.extend(candidates.filter(|c| {
        (criteria.includes_entities || c.is_player())
            && (!criteria.world_limited || c.dimension() == source.dimension)
            && passes(criteria, *c, origin)
    }));
    retain_listed(selector, out, source.lookup);
    if criteria.includes_entities && !criteria.world_limited {
        out.sort_by_key(|c| c.dimension());
    }
    let distance = |c: &&C| origin.distance_squared(c.position());
    match criteria.order {
        Order::Arbitrary => {}
        Order::Nearest => out.sort_by(|a, b| distance(a).total_cmp(&distance(b))),
        Order::Furthest => out.sort_by(|a, b| distance(b).total_cmp(&distance(a))),
        Order::Random => {
            let mut rest = out.as_mut_slice();
            while let Some((last, head)) = core::mem::take(&mut rest).split_last_mut()
                && !head.is_empty()
            {
                if let Some(other) = head.get_mut(random(head.len() + 1)) {
                    core::mem::swap(last, other);
                }
                rest = head;
            }
        }
    }
    if let Some(max) = criteria.max_results {
        out.truncate(max as usize);
    }
    Ok(())
}
