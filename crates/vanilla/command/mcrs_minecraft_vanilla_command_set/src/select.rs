use crate::{BodyView, EntityView, VanillaContext};
use mcrs_command_graph::ArgumentHandle;
use mcrs_minecraft_command::ErrorText;
use mcrs_minecraft_command_argument_vanilla::{EntityArgument, Selector, SelectorKind, Target};
use mcrs_minecraft_command_context::{CommandFailure, Invocation, PlayerEntry};
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_engine_session::PlayerSession;

fn recycle<T, U>(buffer: Vec<T>) -> Vec<U> {
    buffer.into_iter().filter_map(|_| None).collect()
}

#[derive(Default)]
pub struct SelectionBuffers {
    found: Vec<EntityView<'static>>,
    candidates: Vec<EntityView<'static>>,
    picked: Vec<&'static EntityView<'static>>,
}

impl SelectionBuffers {
    pub fn with<'c, R>(&mut self, search: impl FnOnce(&mut Selection<'c>) -> R) -> R {
        let mut selection = Selection {
            found: recycle(core::mem::take(&mut self.found)),
            candidates: recycle(core::mem::take(&mut self.candidates)),
            picked: core::mem::take(&mut self.picked),
        };
        let result = search(&mut selection);
        self.found = recycle(selection.found);
        self.candidates = recycle(selection.candidates);
        self.picked = selection.picked;
        result
    }
}

pub struct Selection<'c> {
    found: Vec<EntityView<'c>>,
    candidates: Vec<EntityView<'c>>,
    picked: Vec<&'static EntityView<'static>>,
}

impl<'c> Selection<'c> {
    pub fn len(&self) -> usize {
        self.found.len()
    }

    pub fn is_empty(&self) -> bool {
        self.found.is_empty()
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = EntityView<'c>> + '_ {
        self.found.iter().copied()
    }

    pub fn first(&self) -> Option<EntityView<'c>> {
        self.found.first().copied()
    }

    pub fn players(&self) -> impl Iterator<Item = &'c PlayerEntry> + '_ {
        self.found.iter().filter_map(|found| match found {
            EntityView::Player(player) => Some(*player),
            EntityView::Body { .. } => None,
        })
    }

    pub fn bodies(&self) -> impl Iterator<Item = BodyView<'c>> + '_ {
        self.found.iter().filter_map(|found| match found {
            EntityView::Player(_) => None,
            EntityView::Body { view, .. } => Some(*view),
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DeadPlayers {
    Select,
    Skip,
}

impl DeadPlayers {
    fn admits(self, view: &EntityView<'_>) -> bool {
        match (self, view) {
            (Self::Skip, EntityView::Player(player)) => player.has_health,
            _ => true,
        }
    }
}

pub fn select<'c>(
    context: &'c VanillaContext,
    call: &Invocation,
    arg: ArgumentHandle<EntityArgument>,
    dead: DeadPlayers,
    out: &mut Selection<'c>,
) -> Result<(), CommandFailure> {
    let selector = context.arg(call, arg)?;
    select_parsed(context, &call.source, &selector, dead, out)
}

pub fn select_parsed<'c>(
    context: &'c VanillaContext,
    state: &SourceState,
    selector: &Selector<'_>,
    dead: DeadPlayers,
    out: &mut Selection<'c>,
) -> Result<(), CommandFailure> {
    let source = context.source(state)?;
    let targets = context.targets();
    let dimension = targets
        .dimensions
        .index_of(state.dimension)
        .unwrap_or_default();
    let me = match (state.player, state.mob) {
        (Some(session), _) => targets.players.get(session).map(EntityView::Player),
        (None, Some(mob)) => context
            .lookup()
            .body(mob)
            .map(|view| EntityView::Body { view, dimension }),
        (None, None) => None,
    }
    .filter(|me| dead.admits(me));
    let mut random = |bound: usize| rand::random_range(0..bound.max(1));
    let mut candidates = recycle(core::mem::take(&mut out.candidates));
    match selector.target {
        Target::Kind(SelectorKind::SelfEntity) => {}
        Target::Uuid(uuid) => {
            candidates.extend(targets.players.iter().map(EntityView::Player));
            candidates.extend(
                context
                    .lookup()
                    .body_by_uuid(uuid.as_u128())
                    .map(|view| EntityView::Body { view, dimension }),
            );
        }
        Target::Name(_) => {
            candidates.extend(targets.players.iter().map(EntityView::Player));
        }
        Target::Kind(_) => {
            candidates.extend(targets.players.iter().map(EntityView::Player));
            if selector.includes_entities() {
                candidates.extend(
                    context
                        .lookup()
                        .bodies()
                        .map(|view| EntityView::Body { view, dimension }),
                );
            }
        }
    }
    candidates.retain(|candidate| dead.admits(candidate));
    let mut picked = recycle(core::mem::take(&mut out.picked));
    let selected = selector.select(
        &source,
        me.as_ref(),
        candidates.iter(),
        &mut random,
        &mut picked,
    );
    out.found.clear();
    out.found.extend(picked.iter().map(|&&candidate| candidate));
    out.picked = recycle(picked);
    candidates.clear();
    out.candidates = candidates;
    selected.map_err(|error| CommandFailure(error.text(selector.input())))
}

#[derive(Clone, Copy)]
pub enum SelfSource {
    Player,
    Entity,
}

impl SelfSource {
    fn require(
        self,
        session: Option<PlayerSession>,
        player: Option<&PlayerEntry>,
    ) -> Result<(), CommandFailure> {
        let (satisfied, key) = match self {
            Self::Player => (player.is_some(), "permissions.requires.player"),
            Self::Entity => (session.is_some(), "permissions.requires.entity"),
        };
        if satisfied {
            Ok(())
        } else {
            Err(CommandFailure::translate(key, vec![]))
        }
    }
}

pub fn select_players<'c>(
    context: &'c VanillaContext,
    call: &Invocation,
    arg: ArgumentHandle<EntityArgument>,
    dead: DeadPlayers,
    out: &mut Selection<'c>,
) -> Result<(), CommandFailure> {
    select(context, call, arg, dead, out)?;
    out.found
        .retain(|found| matches!(found, EntityView::Player(_)));
    if out.is_empty() {
        return Err(CommandFailure::translate(
            "argument.entity.notfound.player",
            vec![],
        ));
    }
    Ok(())
}

pub fn targets_or_self<'c>(
    context: &'c VanillaContext,
    call: &Invocation,
    arg: ArgumentHandle<EntityArgument>,
    none_found: &'static str,
    needs: SelfSource,
    dead: DeadPlayers,
    out: &mut Selection<'c>,
) -> Result<(), CommandFailure> {
    let selector = context.opt(call, arg)?;
    let selector = selector.as_ref();
    parsed_targets_or_self(
        context,
        &call.source,
        selector,
        none_found,
        needs,
        dead,
        out,
    )
}

pub fn parsed_targets_or_self<'c>(
    context: &'c VanillaContext,
    state: &SourceState,
    selector: Option<&Selector<'_>>,
    none_found: &'static str,
    needs: SelfSource,
    dead: DeadPlayers,
    out: &mut Selection<'c>,
) -> Result<(), CommandFailure> {
    if let Some(selector) = selector {
        select_parsed(context, state, selector, dead, out)?;
    } else {
        out.found.clear();
        let session = state.player;
        let player = session.and_then(|session| context.targets().players.get(session));
        out.found.extend(player.map(EntityView::Player));
        if let Some(view) = state.mob.and_then(|mob| context.lookup().body(mob)) {
            let dimension = context
                .targets()
                .dimensions
                .index_of(state.dimension)
                .unwrap_or_default();
            out.found.push(EntityView::Body { view, dimension });
            return Ok(());
        }
        needs.require(session, player)?;
        if player.is_some_and(|player| !dead.admits(&EntityView::Player(player))) {
            out.found.clear();
            return Err(CommandFailure::translate(none_found, vec![]));
        }
        return Ok(());
    }
    if out.is_empty() {
        return Err(CommandFailure::translate(none_found, vec![]));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_math::DVec3;
    use mcrs_minecraft_engine_entity::{Rotation, Transform};
    use mcrs_minecraft_game_mode::GameMode;
    use mcrs_minecraft_pose::Pose;
    use mcrs_minecraft_protocol::uuid::Uuid;

    #[test]
    fn a_selectorless_branch_fails_with_what_its_source_lacks() {
        let session = Some(PlayerSession(1));
        let entry = PlayerEntry {
            session: PlayerSession(1),
            dimension: 0,
            entity: None,
            uuid: Uuid::nil(),
            name: String::from("Steve"),
            transform: Transform {
                translation: DVec3::ZERO,
                rotation: Rotation::new(0.0, 0.0),
            },
            mode: GameMode::Survival,
            dimensions: Pose::Standing.player_dimensions(),
            has_health: true,
        };
        let player = Some(&entry);
        let cases = [
            (
                SelfSource::Player,
                None,
                None,
                Some("permissions.requires.player"),
            ),
            (
                SelfSource::Player,
                session,
                None,
                Some("permissions.requires.player"),
            ),
            (SelfSource::Player, session, player, None),
            (
                SelfSource::Entity,
                None,
                None,
                Some("permissions.requires.entity"),
            ),
            (SelfSource::Entity, session, None, None),
        ];
        for (needs, session, player, key) in cases {
            let expected = key.map(|key| CommandFailure::translate(key, vec![]));
            assert_eq!(needs.require(session, player).err(), expected);
        }
    }
}
