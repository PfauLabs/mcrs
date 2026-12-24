use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::{BVec3, DVec3};
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_argument::EntityAnchorArgument;
use mcrs_minecraft_command_argument_vanilla::{EntityArgument, Selector};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult, Invocation, PlayerEntry};
use mcrs_minecraft_command_coordinate::{
    Coordinates, RotationArgument, RotationValue, Vec3Argument,
};
use mcrs_minecraft_command_effects::{
    AtArgument, Call, CommandOutput, EffectQueue, Feedback, Input, Worlds,
};
use mcrs_minecraft_core::Look;
use mcrs_minecraft_core::LookAnchor;
use mcrs_minecraft_engine_entity::{Rotation, Transform};
use mcrs_minecraft_engine_player_state::Arrival;
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_player_state::{landing, within_world_bounds};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_player_motion_state::{DimensionChange, RelativeRotation, relative_move};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::{ClientboundPlayerLookAt, LookAtEntity};
use mcrs_minecraft_text::{IntoText, Text};
use mcrs_minecraft_vanilla_command_set::{
    DeadPlayers, EntityView, SelectionBuffers, SelfSource, VanillaContext, VanillaNode,
    VanillaNodesExt, select, targets_or_self,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Teleport {
    pub dimension: Entity,
    pub position: DVec3,
    pub rotation: Option<Look>,
    pub relative_position: BVec3,
    pub relative_rotation: RelativeRotation,
    pub facing: Option<Facing>,
    pub anchor: LookAnchor,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Facing {
    Position(DVec3),
    Player {
        player: PlayerSession,
        at: LookAnchor,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TeleportPlayer {
    pub player: PlayerSession,
    pub to: Teleport,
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

fn mob_not_supported() -> CommandFailure {
    CommandFailure(Text::text(
        "teleport does not move or face a mob yet; only players can be victims or facing targets",
    ))
}

fn to_entity(
    context: &VanillaContext,
    call: &Invocation,
    selector: &Selector<'_>,
    found: &mut SelectionBuffers,
) -> Result<Destination, CommandFailure> {
    let entity = one(context, call, selector, found)?;
    let dimension = entity.dimension_label(context.targets(), call.source.dimension);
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
    found: &mut SelectionBuffers,
) -> Result<Destination, CommandFailure> {
    let source = context.source(&call.source)?;
    let (location, rotation, facing) = match goal {
        Goal::Entity(selector) => return to_entity(context, call, &selector, found),
        Goal::LocationFacing {
            location,
            entity,
            anchor,
        } => {
            let EntityView::Player(entity) = one(context, call, &entity, found)? else {
                return Err(mob_not_supported());
            };
            let player = entity.session;
            (location, None, Some(Facing::Player { player, at: anchor }))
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
    mut teleports: ResMut<EffectQueue<TeleportPlayer>>,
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
        if victims.bodies().next().is_some() {
            return Err(mob_not_supported());
        }
        let destination = destination(goal, &context, call.invocation, &mut found_entity)?;
        if !within_world_bounds(destination.to.position) {
            return Err(CommandFailure::translate(
                "commands.teleport.invalidPosition",
                vec![],
            ));
        }
        let Some(first) = victims.players().next() else {
            return Ok(0);
        };
        for victim in victims.players() {
            output.effect(
                &mut teleports,
                TeleportPlayer {
                    player: victim.session,
                    to: destination.to,
                },
            );
        }
        let moved = victims.len();
        let message = success_message(first, moved, destination);
        output.success(call.invocation, message, Feedback::SourceAndOperators);
        Ok(i32::try_from(moved).unwrap_or(i32::MAX))
    })
}

fn success_message(first: &PlayerEntry, moved: usize, destination: Destination) -> Text {
    let single = moved == 1;
    let subject = if single {
        first.display_name()
    } else {
        moved.to_string().into_text()
    };
    let position = destination.to.position;
    match destination.to_entity {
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
                coordinate(position.x),
                coordinate(position.y),
                coordinate(position.z),
            ],
        ),
    }
}

fn facing(
    worlds: &Worlds,
    victim: PlayerSession,
    at: DVec3,
    facing: Facing,
) -> Option<(DVec3, Option<LookAtEntity>)> {
    match facing {
        Facing::Position(position) => Some((position, None)),
        Facing::Player { player, at: part } => {
            let target = worlds.targets().players.get(player)?;
            let position = if player == victim {
                at
            } else {
                target.transform.translation
            };
            let eye_height = f64::from(target.dimensions.eye_height);
            Some((
                mcrs_minecraft_command::anchored(part, position, eye_height),
                Some(LookAtEntity {
                    id: VarInt(player_network_id(player)),
                    anchor: part,
                }),
            ))
        }
    }
}

pub(crate) fn apply(worlds: &mut Worlds, TeleportPlayer { player, to }: TeleportPlayer) {
    let targets = worlds.targets();
    let (Some(victim), Some(destination)) = (
        targets.players.get(player),
        targets.dimensions.index_of(to.dimension),
    ) else {
        tracing::error!(?player, "a teleport names no online player or no dimension");
        return;
    };
    let (origin, current) = (victim.dimension, victim.transform);
    let eye_height = f64::from(victim.dimensions.eye_height);
    let from = OrientationState::facing(current.rotation.yaw(), current.rotation.pitch());
    let look = to
        .rotation
        .map_or(from, |look| OrientationState::facing(look.yaw, look.pitch));
    let dimension_change = if origin == destination {
        DimensionChange::Stays
    } else {
        DimensionChange::Changes
    };
    let step = relative_move(
        current.translation,
        from,
        to.position,
        look,
        to.relative_position,
        to.relative_rotation,
        dimension_change,
    );
    let mut transform = Transform {
        translation: to.position,
        rotation: landing(current, &step).rotation,
    };
    let facing = to
        .facing
        .and_then(|target| facing(worlds, player, to.position, target));
    if let Some((target, _)) = facing {
        let eyes = mcrs_minecraft_command::anchored(to.anchor, to.position, eye_height);
        let look = mcrs_minecraft_command_coordinate::rotation_toward(eyes, target);
        transform.rotation = Rotation::new(look.yaw, look.pitch);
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
    if let Err(error) = worlds.teleport(player, destination, arrival) {
        tracing::error!(?player, "a teleport did not move its victim: {error}");
    }
}
