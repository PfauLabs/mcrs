use std::time::Instant;

use bevy_ecs::change_detection::Ref;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{
    Changed, Commands, DetectChanges, Has, Or, ParallelCommands, Query, Res, Single, With,
};
use bevy_ecs::query::QueryData;
use mcrs_minecraft_collision_query::{NoEntities, Tables, View};
use mcrs_minecraft_collision_table::BlockWorld;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_dimension::{Dimension, GameRules};
use mcrs_minecraft_engine_entity::{Player, Riding};
use mcrs_minecraft_engine_health::Health;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player::VelocitySent;
use mcrs_minecraft_engine_player_state::{SentAbilities, TeleportSync, UnloadedClient};
use mcrs_minecraft_engine_section::{SectionSearch, WorldView};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_game_mode::{Abilities, GameMode, PlayerGameMode};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_mob_effect::ActiveEffects;
use mcrs_minecraft_motion_state::{MotionAttributes, MotionEffects, Transform};
use mcrs_minecraft_move_predict::Change;
use mcrs_minecraft_player_motion_state::{MoveRules, SneakingSpeed, SprintSpeed, WalkingSpeed};
use mcrs_minecraft_protocol_field::LpVec3;
use mcrs_voxel::BoundingBox;

use crate::mismatch_run::{Line, MovementMismatch};
use crate::move_check::MoveCheck;
use crate::move_inbox::{MoveInbox, Report};
use crate::near_zone::has_unpredicted_block;
use crate::recent_blocks::RecentBlocks;

const PUSHER_DISTANCE: i32 = 2;

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct CheckedPlayer {
    entity: Entity,
    check: &'static mut MoveCheck,
    inbox: &'static mut MoveInbox,
    owner: &'static Owner,
    uuid: &'static EntityUuid,
    mode: &'static PlayerGameMode,
    abilities: &'static SentAbilities,
    attributes: Option<Ref<'static, Attributes>>,
    effects: Option<&'static ActiveEffects>,
    health: Option<&'static Health>,
    is_unloaded: Has<UnloadedClient>,
    rides: Has<Riding>,
    has_rules: Has<MoveRules>,
}

impl CheckedPlayerItem<'_, '_> {
    fn is_exempt(&self) -> bool {
        self.is_unloaded
            || self.rides
            || self.has_rules
            || self.mode.0 == GameMode::Spectator
            || self.health.is_some_and(|health| !health.has_health())
    }

    fn tell_changes(&mut self) {
        let check = &mut *self.check;
        check.tell_abilities(
            Change::Abilities {
                may_fly: Abilities::new(self.mode.0).may_fly,
                flying: self.abilities.flying.0,
                flight_speed: self.abilities.speeds.flying,
            },
            self.inbox.flying.take(),
        );
        if let Some(attributes) = &self.attributes
            && (attributes.is_changed() || !check.knows_attributes())
        {
            let instances = attributes.instances();
            check.tell_attributes(Change::Attributes {
                attributes: MotionAttributes::of(instances),
                walking_speed: WalkingSpeed::of(instances),
                sneaking_speed: SneakingSpeed::of(instances),
                sprint_speed: SprintSpeed::of(instances),
            });
        }
        let effects = self.effects.map_or_else(MotionEffects::default, |effects| {
            MotionEffects::of(effects.amplifiers())
        });
        check.tell_effects(Change::Effects(effects));
    }

    fn event(&self, line: Line) -> MovementMismatch {
        MovementMismatch {
            player: self.entity,
            session: self.owner.0,
            uuid: *self.uuid,
            phase: line.phase,
            suppressed: line.suppressed,
        }
    }
}

type Pushers<'w, 's> = Query<'w, 's, &'static Transform, Or<(With<Player>, With<Health>)>>;

pub(crate) fn check_movement(
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    tables: Res<Baked<Tables>>,
    rules: Res<GameRules>,
    recent: Res<RecentBlocks>,
    search: SectionSearch,
    pushers: Pushers,
    mut players: Query<CheckedPlayer>,
    commands: ParallelCommands,
) {
    let Some(blocks) = world.get(*dimension) else {
        return;
    };
    let block_world = BlockWorld {
        blocks: &blocks,
        table: &tables.collision,
    };
    let view = View::new(&block_world, &NoEntities, &tables);
    let is_off = !rules.is_on(GameRule::PlayerMovementCheck);
    let now = Instant::now();
    let recent = &*recent;
    players.par_iter_mut().for_each(|mut player| {
        if std::mem::take(&mut player.inbox.lost_reports) {
            player.check.restart();
        }
        player.tell_changes();
        let is_exempt = is_off || player.is_exempt();
        let entity = player.entity;
        let is_unpredicted = |zone: BoundingBox| {
            has_unpredicted_block(&blocks, &tables.collision, zone)
                || recent.touch(zone)
                || has_pusher(&search, &pushers, entity, zone)
        };
        let mut reports = std::mem::take(&mut player.inbox.reports);
        for report in reports.drain(..) {
            let tick = match report {
                Report::Accept { id, position } => {
                    player.check.accept(id, position);
                    continue;
                }
                Report::Tick(tick) => tick,
            };
            let is_exempt = is_exempt || tick.is_unloaded;
            if let Some(line) = player
                .check
                .tick(view, tick, now, is_exempt, is_unpredicted)
            {
                let event = player.event(line);
                commands.command_scope(|mut commands| commands.trigger(event));
            }
        }
        player.inbox.reports = reports;
    });
}

fn has_pusher(
    search: &SectionSearch,
    pushers: &Pushers,
    player: Entity,
    zone: BoundingBox,
) -> bool {
    let zone = zone.inflated(PUSHER_DISTANCE);
    let mut found = false;
    search.entities_of_sections_in(zone.min.as_dvec3(), zone.max.as_dvec3(), |entity| {
        found |= entity != player
            && pushers
                .get(entity)
                .is_ok_and(|at| zone.is_inside(at.translation.into()));
    });
    found
}

pub(crate) fn note_velocity(sent: On<VelocitySent>, mut players: Query<&mut MoveCheck>) {
    if let Ok(mut check) = players.get_mut(sent.entity) {
        check.tell(Change::Motion(LpVec3(sent.velocity).rounded().0));
    }
}

pub(crate) fn note_teleports(
    mut players: Query<(&TeleportSync, &mut MoveCheck), Changed<TeleportSync>>,
) {
    for (sync, mut check) in &mut players {
        check.note_teleport(sync);
    }
}

pub(crate) fn end_run_of_leaver(
    removed: On<Remove<MoveCheck>>,
    mut players: Query<(&mut MoveCheck, &Owner, &EntityUuid)>,
    mut commands: Commands,
) {
    if let Ok((mut check, &Owner(session), &uuid)) = players.get_mut(removed.entity)
        && let Some(line) = check.end_run(Instant::now())
    {
        commands.trigger(MovementMismatch {
            player: removed.entity,
            session,
            uuid,
            phase: line.phase,
            suppressed: line.suppressed,
        });
    }
}
