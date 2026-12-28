use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_ecs::system::Command;
use bevy_math::{BVec3, DVec3};
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_argument::EntityAnchorArgument;
use mcrs_minecraft_command_argument_vanilla::{EntityArgument, Selector};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult, Invocation};
use mcrs_minecraft_command_coordinate::{
    Coordinates, RotationArgument, RotationValue, Vec3Argument,
};
use mcrs_minecraft_command_effects::{
    AtArgument, Call, CommandOutput, EffectQueue, Feedback, Input, PlayerChangeError, Worlds,
};
use mcrs_minecraft_core::Look;
use mcrs_minecraft_core::LookAnchor;
use mcrs_minecraft_engine_dimension::DimensionLabel;
use mcrs_minecraft_engine_entity::{Rotation, Transform, Velocity};
use mcrs_minecraft_engine_entity_motion::{
    EntityTeleportRequest, TeleportBodyYaw, TeleportRefusal, TeleportVelocity, entity_dimensions,
};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_state::Arrival;
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_player_state::{landing, within_world_bounds};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_player_motion_state::{
    DimensionChange, RelativeRotation, Teleport as Step, relative_move, teleported,
};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::{ClientboundPlayerLookAt, LookAtEntity};
use mcrs_minecraft_replication::wire_id;
use mcrs_minecraft_text::{IntoText, Text};
use mcrs_minecraft_vanilla_command_set::{
    DeadPlayers, EntityView, SelectionBuffers, SelfSource, VanillaContext, VanillaNode,
    VanillaNodesExt, select, targets_or_self,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Teleport {
    pub dimension: Entity,
    pub position: DVec3,
    pub rotation: Option<Look>,
    pub relative_position: BVec3,
    pub relative_rotation: RelativeRotation,
    pub facing: Option<Facing>,
    pub anchor: LookAnchor,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Facing {
    Position(DVec3),
    Player {
        player: PlayerSession,
        at: LookAnchor,
    },
    Entity {
        entity: Entity,
        id: EntityId,
        at: LookAnchor,
    },
}

pub(crate) struct TeleportVictims {
    victims: Vec<Victim>,
    destination: Destination,
    invocation: Invocation,
}

struct Victim {
    mover: Mover,
    name: Text,
}

struct Move<'a> {
    victims: Option<Selector<'a>>,
    goal: Goal<'a>,
}

enum Goal<'a> {
    Entity(Selector<'a>),
    Location {
        location: Coordinates,
        turn: Turn,
    },
    LocationFacing {
        location: Coordinates,
        entity: Selector<'a>,
        anchor: LookAnchor,
    },
}

enum Turn {
    Keep,
    Rotate(RotationValue),
    FacePosition(Coordinates),
}

impl Input for Move<'_> {
    type At<'a> = Move<'a>;
}

impl<'a> Move<'a> {
    fn victims(victims: Selector<'a>, location: Coordinates, turn: Turn) -> Self {
        Self {
            victims: Some(victims),
            goal: Goal::Location { location, turn },
        }
    }

    fn victims_facing(
        victims: Selector<'a>,
        location: Coordinates,
        entity: Selector<'a>,
        anchor: LookAnchor,
    ) -> Self {
        Self {
            victims: Some(victims),
            goal: Goal::LocationFacing {
                location,
                entity,
                anchor,
            },
        }
    }
}

pub(crate) fn add(app: &mut App) {
    app.add_command("teleport", |teleport| {
        let mut teleport = teleport.requires(CommandLevel::Gamemasters).alias("tp");
        teleport
            .arg("location", Vec3Argument::CENTERED)
            .in_any_world()
            .runs_with(teleport_victims, |(location,), _| Move {
                victims: None,
                goal: Goal::Location {
                    location,
                    turn: Turn::Keep,
                },
            });
        teleport
            .arg("destination", EntityArgument::ONE_ENTITY)
            .in_any_world()
            .runs_with(teleport_victims, |(destination,), _| Move {
                victims: None,
                goal: Goal::Entity(destination),
            });
        let mut targets = teleport.arg("targets", EntityArgument::ENTITIES);
        location_tree(targets.arg("location", Vec3Argument::CENTERED));
        targets
            .arg("destination", EntityArgument::ONE_ENTITY)
            .in_any_world()
            .runs_with(teleport_victims, |(victims, destination), _| Move {
                victims: Some(victims),
                goal: Goal::Entity(destination),
            });
    });
}

type LocationPath = (EntityArgument, Vec3Argument);

fn location_tree(node: VanillaNode<LocationPath, AtArgument>) {
    let mut location = node
        .in_any_world()
        .runs_with(teleport_victims, |(victims, location), _| {
            Move::victims(victims, location, Turn::Keep)
        });
    location
        .arg("rotation", RotationArgument)
        .in_any_world()
        .runs_with(teleport_victims, |(victims, location, rotation), _| {
            Move::victims(victims, location, Turn::Rotate(rotation))
        });
    let mut facing = location.literal("facing");
    facing
        .literal("entity")
        .arg("facingEntity", EntityArgument::ONE_ENTITY)
        .in_any_world()
        .runs_with(teleport_victims, |(victims, location, entity), _| {
            Move::victims_facing(victims, location, entity, LookAnchor::default())
        })
        .arg("facingAnchor", EntityAnchorArgument)
        .in_any_world()
        .runs_with(
            teleport_victims,
            |(victims, location, entity, anchor), _| {
                Move::victims_facing(victims, location, entity, anchor)
            },
        );
    facing
        .arg("facingLocation", Vec3Argument::CENTERED)
        .in_any_world()
        .runs_with(teleport_victims, |(victims, location, facing), _| {
            Move::victims(victims, location, Turn::FacePosition(facing))
        });
}

struct Destination {
    to: Teleport,
    to_entity: Option<Text>,
}

fn one<'c>(
    context: &'c VanillaContext,
    call: &Invocation,
    selector: &Selector<'_>,
    found: &mut SelectionBuffers,
) -> Result<EntityView<'c>, CommandFailure> {
    let first = found.with(|out| {
        select(context, &call.source, selector, DeadPlayers::Select, out)?;
        Ok::<_, CommandFailure>(out.first())
    })?;
    first.ok_or_else(|| CommandFailure::translate("argument.entity.notfound.entity", vec![]))
}

fn entity_stays_in_its_dimension() -> CommandFailure {
    CommandFailure(Text::text(
        "teleport does not move an entity that is not a player to another dimension yet",
    ))
}

fn to_entity(
    context: &VanillaContext,
    call: &Invocation,
    here: Entity,
    selector: &Selector<'_>,
    found: &mut SelectionBuffers,
) -> Result<Destination, CommandFailure> {
    let entity = one(context, call, selector, found)?;
    let dimension = entity.dimension_label(context.targets(), here);
    Ok(Destination {
        to: Teleport {
            dimension,
            position: entity.position(),
            rotation: Some(entity.look()),
            relative_position: BVec3::FALSE,
            relative_rotation: RelativeRotation {
                yaw: false,
                pitch: false,
            },
            facing: None,
            anchor: call.source.anchor,
        },
        to_entity: Some(entity.display_name()),
    })
}

fn destination(
    goal: Goal<'_>,
    context: &VanillaContext,
    call: &Invocation,
    here: Entity,
    found: &mut SelectionBuffers,
) -> Result<Destination, CommandFailure> {
    let source = context.source(&call.source)?;
    let (location, rotation, facing) = match goal {
        Goal::Entity(selector) => return to_entity(context, call, here, &selector, found),
        Goal::LocationFacing {
            location,
            entity,
            anchor,
        } => {
            let target = match one(context, call, &entity, found)? {
                EntityView::Player(player) => Facing::Player {
                    player: player.session,
                    at: anchor,
                },
                EntityView::NonPlayer { view, .. } => Facing::Entity {
                    entity: view.entity,
                    id: view.id,
                    at: anchor,
                },
            };
            (location, None, Some(target))
        }
        Goal::Location { location, turn } => match turn {
            Turn::Keep => (location, None, None),
            Turn::Rotate(rotation) => (location, Some(rotation), None),
            Turn::FacePosition(position) => {
                let at =
                    position.position(source.position, source.anchor_position(), source.look());
                (location, None, Some(Facing::Position(at)))
            }
        },
    };
    Ok(Destination {
        to: Teleport {
            dimension: call.source.dimension,
            position: location.position(source.position, source.anchor_position(), source.look()),
            rotation: rotation.map(|rotation| rotation.resolve(source.look())),
            relative_position: location.relative(),
            relative_rotation: rotation.map_or(
                RelativeRotation {
                    yaw: true,
                    pitch: true,
                },
                |rotation| RelativeRotation {
                    yaw: rotation.yaw.relative,
                    pitch: rotation.pitch.relative,
                },
            ),
            facing,
            anchor: source.anchor,
        },
        to_entity: None,
    })
}

fn coordinate(value: f64) -> Text {
    format!("{value:.6}").into_text()
}

fn teleport_victims(
    call: Call<Move>,
    context: VanillaContext,
    mut output: CommandOutput,
    mut teleports: ResMut<EffectQueue<TeleportVictims>>,
    here: Res<DimensionLabel>,
    mut found_victims: Local<SelectionBuffers>,
    mut found_entity: Local<SelectionBuffers>,
) -> CommandResult {
    let Move {
        victims: selector,
        goal,
    } = call.input;
    found_victims.with(|victims| {
        targets_or_self(
            &context,
            &call.invocation.source,
            selector.as_ref(),
            "argument.entity.notfound.entity",
            SelfSource::Entity,
            DeadPlayers::Skip,
            victims,
        )?;
        let destination = destination(goal, &context, call.invocation, here.0, &mut found_entity)?;
        if !within_world_bounds(destination.to.position) {
            return Err(CommandFailure::translate(
                "commands.teleport.invalidPosition",
                vec![],
            ));
        }
        if destination.to.dimension != here.0 && victims.snapshots().next().is_some() {
            return Err(entity_stays_in_its_dimension());
        }
        let victims: Vec<Victim> = victims
            .iter()
            .map(|victim| Victim {
                name: victim.display_name(),
                mover: match victim {
                    EntityView::Player(player) => Mover::Player(player.session),
                    EntityView::NonPlayer { view, .. } => Mover::Entity(view.entity),
                },
            })
            .collect();
        let selected = victims.len();
        if selected > 0 {
            output.effect(
                &mut teleports,
                TeleportVictims {
                    victims,
                    destination,
                    invocation: call.invocation.clone(),
                },
            );
        }
        Ok(i32::try_from(selected).unwrap_or(i32::MAX))
    })
}

fn success_message(first: Text, moved: usize, at: DVec3, to_entity: Option<Text>) -> Text {
    let single = moved == 1;
    let subject = if single {
        first
    } else {
        moved.to_string().into_text()
    };
    match to_entity {
        Some(entity) => Text::translate(
            if single {
                "commands.teleport.success.entity.single"
            } else {
                "commands.teleport.success.entity.multiple"
            },
            vec![subject, entity],
        ),
        None => Text::translate(
            if single {
                "commands.teleport.success.location.single"
            } else {
                "commands.teleport.success.location.multiple"
            },
            vec![
                subject,
                coordinate(at.x),
                coordinate(at.y),
                coordinate(at.z),
            ],
        ),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mover {
    Player(PlayerSession),
    Entity(Entity),
}

fn facing(
    worlds: &mut Worlds,
    mover: Mover,
    at: DVec3,
    facing: Facing,
) -> Option<(DVec3, Option<LookAtEntity>)> {
    let (part, position, eye_height, id) = match facing {
        Facing::Position(position) => return Some((position, None)),
        Facing::Player { player, at: part } => {
            let target = worlds.targets().players.get(player)?;
            let position = if mover == Mover::Player(player) {
                at
            } else {
                target.transform.translation
            };
            let eye_height = target.dimensions.eye_height;
            (
                part,
                position,
                eye_height,
                VarInt(player_network_id(player)),
            )
        }
        Facing::Entity {
            entity,
            id,
            at: part,
        } => {
            let target = worlds.world_mut().get_entity(entity).ok()?;
            let held = target.get::<Transform>()?.translation;
            let position = if mover == Mover::Entity(entity) {
                at
            } else {
                held
            };
            let eye_height =
                entity_dimensions(*target.get::<EntityType>()?, target.get::<Attributes>())?
                    .eye_height;
            (part, position, eye_height, wire_id(id))
        }
    };
    Some((
        mcrs_minecraft_command::anchored(part, position, f64::from(eye_height)),
        Some(LookAtEntity { id, anchor: part }),
    ))
}

fn step_of(current: Transform, to: &Teleport, dimension_change: DimensionChange) -> Step {
    let from = OrientationState::facing(current.rotation.yaw(), current.rotation.pitch());
    let look = to
        .rotation
        .map_or(from, |look| OrientationState::facing(look.yaw, look.pitch));
    relative_move(
        current.translation,
        from,
        to.position,
        look,
        to.relative_position,
        to.relative_rotation,
        dimension_change,
    )
}

fn turned_to(from: Transform, anchor: LookAnchor, eye_height: f32, target: DVec3) -> Rotation {
    let eyes = mcrs_minecraft_command::anchored(anchor, from.translation, f64::from(eye_height));
    let look = mcrs_minecraft_command_coordinate::rotation_toward(eyes, target);
    Rotation::new(look.yaw, look.pitch)
}

pub(crate) fn apply(
    worlds: &mut Worlds,
    TeleportVictims {
        victims,
        destination,
        invocation,
    }: TeleportVictims,
) {
    let moved: Vec<(Text, Moved)> = victims
        .into_iter()
        .filter_map(|Victim { mover, name }| {
            let done = match mover {
                Mover::Player(player) => move_player(worlds, player, destination.to),
                Mover::Entity(entity) => move_entity(worlds, entity, destination.to),
            };
            done.map(|moved| (name, moved))
        })
        .collect();
    let count = moved.len();
    let redirected = moved
        .iter()
        .any(|(_, moved)| matches!(moved, Moved::Redirected(_)));
    match moved.into_iter().next() {
        Some((first, Moved::AsAsked(at) | Moved::Redirected(at))) => {
            let to_entity = destination.to_entity.filter(|_| !redirected);
            let message = success_message(first, count, at, to_entity);
            worlds.success(&invocation, message, Feedback::SourceAndOperators);
        }
        None => worlds.fail(&invocation, CommandFailure::failed()),
    }
}

#[derive(Clone, Copy)]
enum Moved {
    AsAsked(DVec3),
    Redirected(DVec3),
}

fn move_player(worlds: &mut Worlds, player: PlayerSession, to: Teleport) -> Option<Moved> {
    let targets = worlds.targets();
    let (Some(victim), Some(destination)) = (
        targets.players.get(player),
        targets.dimensions.index_of(to.dimension),
    ) else {
        tracing::error!(?player, "a teleport names no online player or no dimension");
        return None;
    };
    let (origin, current) = (victim.dimension, victim.transform);
    let eye_height = victim.dimensions.eye_height;
    let dimension_change = if origin == destination {
        DimensionChange::Stays
    } else {
        DimensionChange::Changes
    };
    let step = step_of(current, &to, dimension_change);
    let mut transform = Transform {
        translation: to.position,
        rotation: landing(current, &step).rotation,
    };
    let facing = to
        .facing
        .and_then(|target| facing(worlds, Mover::Player(player), to.position, target));
    if let Some((target, _)) = facing {
        transform.rotation = turned_to(transform, to.anchor, eye_height, target);
    }
    let arrival = Arrival {
        transform,
        position: step.position,
        look: Look {
            yaw: step.yaw,
            pitch: step.pitch,
        },
        flags: step.relative,
        look_at: facing.map(|(target, entity)| ClientboundPlayerLookAt {
            from: to.anchor,
            target,
            entity,
        }),
        ..Arrival::absolute(transform)
    };
    let asked = worlds.targets().dimensions.get(destination)?.key.clone();
    match worlds.teleport(player, destination, arrival) {
        Ok(accepted) => {
            let at = accepted.arrival.transform.translation;
            Some(
                if accepted.to == asked && accepted.arrival.transform == transform {
                    Moved::AsAsked(at)
                } else {
                    Moved::Redirected(at)
                },
            )
        }
        Err(error @ PlayerChangeError::Cancelled) => {
            tracing::debug!(?player, "a teleport did not move its victim: {error}");
            None
        }
        Err(error) => {
            tracing::error!(?player, "a teleport did not move its victim: {error}");
            None
        }
    }
}

fn move_entity(worlds: &mut Worlds, entity: Entity, to: Teleport) -> Option<Moved> {
    let facing = to
        .facing
        .and_then(|target| facing(worlds, Mover::Entity(entity), to.position, target));
    let world = worlds.world_mut();
    let held = world.get_entity(entity).ok().and_then(|victim| {
        let current = *victim.get::<Transform>()?;
        let velocity = victim.get::<Velocity>()?.0;
        let eye_height =
            entity_dimensions(*victim.get::<EntityType>()?, victim.get::<Attributes>())?.eye_height;
        Some((current, velocity, eye_height))
    });
    let (current, velocity, eye_height) = held?;
    let step = step_of(current, &to, DimensionChange::Stays);
    let moved = teleported(
        current.translation,
        velocity,
        current.rotation.into(),
        &step,
    );
    let mut rotation = Rotation::new(moved.look.yaw, moved.look.pitch);
    let mut body_yaw = TeleportBodyYaw::Keep;
    if let Some((target, _)) = facing {
        let from = Transform {
            translation: to.position,
            rotation,
        };
        rotation = turned_to(from, to.anchor, eye_height, target);
        body_yaw = TeleportBodyYaw::FollowRotation;
    }
    let request = EntityTeleportRequest {
        entity,
        position: to.position,
        rotation,
        body_yaw,
        velocity: TeleportVelocity::Set(moved.velocity.with_y(0.0)),
    };
    let outcome = request.apply(world);
    match outcome {
        Ok(()) => {}
        Err(TeleportRefusal::Cancelled) => {
            tracing::debug!(?entity, "an observer cancelled a teleport");
        }
        Err(refusal) => {
            tracing::error!(?entity, ?refusal, "a teleport did not move its victim");
        }
    }
    outcome.ok()?;
    let asked = Transform {
        translation: to.position,
        rotation,
    };
    let arrived = world.get::<Transform>(entity).map_or(asked, |held| *held);
    Some(if arrived == asked {
        Moved::AsAsked(arrived.translation)
    } else {
        Moved::Redirected(arrived.translation)
    })
}
