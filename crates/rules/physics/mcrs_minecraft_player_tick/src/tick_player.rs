use glam::DVec3;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_trig as trig;
use mcrs_minecraft_trig::Sine;
use mcrs_voxel::BlockPos;

use crate::PoseInputs;
use crate::select_pose;
use crate::select_pose::pose_box_collides;
use mcrs_minecraft_collision_query::BodyView;
use mcrs_minecraft_collision_query::Scratch;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_shape::BlockFlags;
use mcrs_minecraft_collision_shape::CLIP;
use mcrs_minecraft_collision_shape::COLLISION;
use mcrs_minecraft_collision_shape::Collider;
use mcrs_minecraft_collision_shape::CollisionTable;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::QueryVariant;
use mcrs_minecraft_collision_world::ShapeContext;
use mcrs_minecraft_collision_world::block_at;
use mcrs_minecraft_collision_world::entity_shape;
use mcrs_minecraft_collision_world::floor_block;
use mcrs_minecraft_collision_world::fluid_at;
use mcrs_minecraft_collision_world::state_at;
use mcrs_minecraft_entity_tick::BlockAction;
use mcrs_minecraft_entity_tick::MovePath;
use mcrs_minecraft_entity_tick::Mover;
use mcrs_minecraft_entity_tick::Physics;
use mcrs_minecraft_entity_tick::Side;
use mcrs_minecraft_entity_tick::applied_dy;
use mcrs_minecraft_entity_tick::block_effects;
use mcrs_minecraft_entity_tick::block_effects::EffectContext;
use mcrs_minecraft_entity_tick::fluid;
use mcrs_minecraft_entity_tick::jump;
use mcrs_minecraft_entity_tick::travel;
use mcrs_minecraft_entity_tick::travel::TravelInput;
use mcrs_minecraft_motion_state::MoveInput;
use mcrs_minecraft_motion_state::Orientation;
use mcrs_minecraft_motion_state::StuckIgnore;
use mcrs_minecraft_player_motion_state::PlayerState;

const DRAG: f32 = 0.98;
const JUMP_DELAY: u8 = 10;
const FLIGHT_WINDOW: u8 = 7;
const WORLD_EDGE: f64 = 2.999_999_9e7;
const FLIGHT_IMPULSE: f32 = 3.0;
const SWIM_AMOUNT_STEP: f32 = 0.09;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerInput {
    pub keys: Keys,
    pub rotation: Orientation,
    pub facts: PlayerFacts,
    pub push: DVec3,
}

pub fn tick_player<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    side: Side,
    start: &PlayerState,
    input: &PlayerInput,
    out: &mut PlayerState,
    actions: &mut Vec<BlockAction>,
    scratch: &mut Scratch,
) {
    *out = *start;
    out.body.velocity += input.push;
    let keys = input.keys;
    let facts = input.facts;
    let yaw = input.rotation.yaw;
    let dimensions = out.attributes.player_dimensions(out.pose);
    fluid::update_fluid_contact(
        view,
        dimensions,
        &mut out.body,
        !(start.flight0 || facts.spectator),
        true,
        facts.ultrawarm,
    );
    if facts.spectator || facts.passenger {
        out.body.flags.on_ground = false;
    }
    out.sprint_timer = out.sprint_timer.saturating_sub(1);
    out.crouching = crouch_state(view, start, &facts, scratch);
    let move_input = input_vector(&keys, out, &facts);
    if !facts.spectator && !facts.passenger {
        push_out_of_blocks(view.world, &view.tables.collision, out);
    }
    let sprint = sprint_state(start, out, &keys, &facts, move_input.forward);
    let flight = flight_steps(view, side, start, out, input, sprint);
    let feet_in_water = fluid::is_water_at(
        view.world,
        &view.tables.collision,
        block_at(out.body.position),
    );
    out.swimming = if flight || facts.passenger {
        false
    } else if out.swimming {
        sprint && out.body.in_water
    } else {
        sprint && out.body.eyes_in_water && feet_in_water
    };
    out.jump_delay = out.jump_delay.saturating_sub(1);
    zero_small_speeds(&mut out.body.velocity);
    let attributes = out.attributes;
    let mut body = out.body;
    player_jump(
        view,
        out,
        &mut body,
        &keys,
        flight,
        sprint,
        yaw,
        dimensions.eye_height,
    );
    if out.swimming && !flight && !facts.passenger {
        apply_swim_pitch(view, &mut body, input.rotation.pitch, keys.jump);
    }
    if out.effects.slow_falling || out.effects.levitation.is_some() {
        body.fall_distance = 0.0;
    }
    let mover = Mover {
        physics: physics_of(&facts),
        shift: keys.shift,
        keeps_to_edges: !flight,
        intent: (side == Side::OwnClient).then(|| intent(move_input, yaw)),
        ..player_mover(out.key, side, out)
    };
    let start_position = body.position;
    let air_speed = air_speed(flight, sprint, out.flight_speed);
    let travel_input = TravelInput {
        mover: &mover,
        attributes: &attributes,
        effects: &out.effects,
        input: move_input,
        speed: movement_speed(out, sprint),
        air_speed,
        yaw,
        jump: keys.jump,
        omnidirectional: false,
        climbs_powder_snow: false,
        player: true,
        flying: flight,
        sprinting: sprint,
        eye_height: dimensions.eye_height,
    };
    let kept_y = body.velocity.y;
    let moved = travel::travel(view, &travel_input, &mut body, scratch);
    if flight && !facts.passenger {
        body.velocity.y = kept_y * 0.6;
    }
    let dy = applied_dy(&moved.resolved, start_position, body.position);
    let context = EffectContext {
        mover: &mover,
        stuck_ignore: StuckIgnore::None,
        powder_snow_needs_inside: true,
        path: MovePath {
            start: start_position,
            end: body.position,
        },
        dy,
        flying: flight,
        updates_fall: true,
        weaving: out.effects.weaving,
    };
    block_effects::apply(view, &context, &mut body, None, actions);
    fluid::apply_bubble_columns(view, dimensions, &mut body, flight);
    let flight_end = flight && !(body.flags.on_ground && !facts.spectator);
    body.position.x = body.position.x.clamp(-WORLD_EDGE, WORLD_EDGE);
    body.position.z = body.position.z.clamp(-WORLD_EDGE, WORLD_EDGE);
    out.body = body;
    let pose_inputs = PoseInputs {
        current: out.pose,
        entity: out.query_entity(),
        scale: out.attributes.scale as f32,
        sleeping: facts.sleeping,
        swimming: out.swimming,
        fall_flying: facts.fall_flying,
        spin_attack: facts.spin_attack,
        shift: keys.shift,
        flight: flight_end,
        spectator: facts.spectator,
        passenger: facts.passenger,
    };
    out.pose = select_pose(view, &pose_inputs, scratch);
    out.prev_swim_amount = start.swim_amount;
    out.swim_amount = if out.pose == Pose::Swimming {
        (start.swim_amount + SWIM_AMOUNT_STEP).min(1.0)
    } else {
        (start.swim_amount - SWIM_AMOUNT_STEP).max(0.0)
    };
    out.shift0 = keys.shift;
    out.jump0 = keys.jump;
    out.forward0 = move_input.forward;
    out.sprint0 = sprint;
    out.flight0 = flight_end;
}

fn flight_steps<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    side: Side,
    start: &PlayerState,
    out: &mut PlayerState,
    input: &PlayerInput,
    sprint: bool,
) -> bool {
    let flight = flight_state(start, out, &input.keys, &input.facts);
    if flight && !start.flight0 && out.body.flags.on_ground {
        let mut body = out.body;
        let sprint_yaw = sprint.then_some(input.rotation.yaw);
        let strength = out.attributes.jump_strength;
        jump(
            view,
            &mut body,
            strength,
            out.effects.jump_boost,
            sprint_yaw,
        );
        out.body = body;
    }
    if flight && side == Side::OwnClient {
        out.body.velocity.y += flight_impulse(&input.keys, out.flight_speed);
    }
    out.jump_timer = out.jump_timer.saturating_sub(1);
    if flight {
        out.body.fall_distance = 0.0;
    }
    flight
}

pub fn player_mover(key: EntityUuid, side: Side, state: &PlayerState) -> Mover {
    let attributes = &state.attributes;
    Mover {
        step_height: attributes.step_height as f32,
        restitution: attributes.bounciness,
        gravity: attributes.gravity,
        vertical_drag: travel::modifier(DRAG, attributes.air_drag_modifier as f32),
        movement_efficiency: Some(attributes.movement_efficiency as f32),
        ..Mover::new(key, attributes.player_dimensions(state.pose), side)
    }
}

fn physics_of(facts: &PlayerFacts) -> Physics {
    if facts.spectator {
        Physics::Pass
    } else {
        Physics::Collide
    }
}

fn flight_impulse(keys: &Keys, flight_speed: f32) -> f64 {
    let direction = f64::from(i8::from(keys.jump) - i8::from(keys.shift));
    direction * f64::from(flight_speed * FLIGHT_IMPULSE)
}

pub fn zero_small_speeds(velocity: &mut DVec3) {
    if velocity.x * velocity.x + velocity.z * velocity.z < 9.0e-6 {
        velocity.x = 0.0;
        velocity.z = 0.0;
    }
    if velocity.y.abs() < 0.003 {
        velocity.y = 0.0;
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "jump needs the view, player state, body, keys, flight, sprint, yaw and eye height"
)]
fn player_jump<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    out: &mut PlayerState,
    body: &mut mcrs_minecraft_motion_state::Body,
    keys: &Keys,
    flight: bool,
    sprint: bool,
    yaw: f32,
    eye_height: f32,
) {
    if !keys.jump || flight {
        out.jump_delay = 0;
        return;
    }
    let threshold = fluid::fluid_jump_threshold(eye_height);
    let swim_water = body.in_water && (!body.flags.on_ground || body.water_height > threshold);
    let swim_lava =
        !swim_water && body.in_lava && (!body.flags.on_ground || body.lava_height > threshold);
    if swim_water || swim_lava {
        body.velocity.y += fluid::FLUID_JUMP_IMPULSE;
        return;
    }
    if !body.flags.on_ground || out.jump_delay != 0 {
        return;
    }
    let strength = out.attributes.jump_strength;
    jump(
        view,
        body,
        strength,
        out.effects.jump_boost,
        sprint.then_some(yaw),
    );
    out.jump_delay = JUMP_DELAY;
}

fn apply_swim_pitch<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    body: &mut mcrs_minecraft_motion_state::Body,
    pitch: f32,
    jump_held: bool,
) {
    let angle = trig::radians_from_degrees(pitch);
    let look_y = -f64::from(Sine::Nearest.sin(angle));
    let rate = if look_y < -0.2 { 0.085 } else { 0.06 };
    let above = block_at(DVec3::new(
        body.position.x,
        body.position.y + 1.0 - 0.1,
        body.position.z,
    ));
    let has_fluid_above = fluid_at(view.world, &view.tables.collision, above).is_some();
    if look_y <= 0.0 || jump_held || has_fluid_above {
        body.velocity.y += (look_y - body.velocity.y) * rate;
    }
}

fn air_speed(flight: bool, sprint: bool, flight_speed: f32) -> f32 {
    if flight {
        if sprint {
            flight_speed * 2.0
        } else {
            flight_speed
        }
    } else if sprint {
        0.025_999_999
    } else {
        0.02
    }
}

fn movement_speed(state: &PlayerState, sprint: bool) -> f32 {
    let value = if sprint {
        state.sprint_speed.0
    } else {
        state.attributes.movement_speed
    };
    value as f32
}

fn input_vector(keys: &Keys, state: &PlayerState, facts: &PlayerFacts) -> MoveInput {
    let axis = |positive: bool, negative: bool| f32::from(i8::from(positive) - i8::from(negative));
    let mut left = axis(keys.left, keys.right);
    let mut forward = axis(keys.forward, keys.back);
    let length = (left * left + forward * forward).sqrt();
    if length < 1.0e-4 {
        left = 0.0;
        forward = 0.0;
    } else {
        left /= length;
        forward /= length;
        left *= DRAG;
        forward *= DRAG;
    }
    if state.item_use.using && !facts.passenger {
        left *= state.item_use.speed_multiplier;
        forward *= state.item_use.speed_multiplier;
    }
    let crawling = state.pose == Pose::Swimming && !state.body.in_water;
    if state.crouching || crawling {
        let factor = state.attributes.sneaking_speed as f32;
        left *= factor;
        forward *= factor;
    }
    let length = (left * left + forward * forward).sqrt();
    if length > 0.0 {
        let scale = 1.0 / length;
        let (unit_left, unit_forward) = (left * scale, forward * scale);
        let (small, large) = if unit_left.abs() < unit_forward.abs() {
            (unit_left.abs(), unit_forward.abs())
        } else {
            (unit_forward.abs(), unit_left.abs())
        };
        let ratio = small / large;
        let target = (length * (1.0 + ratio * ratio).sqrt()).min(1.0);
        left = unit_left * target;
        forward = unit_forward * target;
    }
    MoveInput {
        sideways: left,
        vertical: 0.0,
        forward,
    }
}

fn intent(input: MoveInput, yaw: f32) -> DVec3 {
    let angle = trig::radians_from_degrees(yaw);
    let sin = f64::from(Sine::Nearest.sin(angle));
    let cos = f64::from(Sine::Nearest.cos(angle));
    let x = f64::from(input.sideways);
    let z = f64::from(input.forward);
    DVec3::new(x * cos - z * sin, 0.0, z * cos + x * sin)
}

fn crouch_state<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    start: &PlayerState,
    facts: &PlayerFacts,
    scratch: &mut Scratch,
) -> bool {
    if start.flight0 || start.swimming || facts.passenger {
        return false;
    }
    if collides_in(view, start, Pose::Crouching, scratch) {
        return false;
    }
    start.shift0 || (!facts.sleeping && collides_in(view, start, Pose::Standing, scratch))
}

fn sprint_state(
    start: &PlayerState,
    out: &mut PlayerState,
    keys: &Keys,
    facts: &PlayerFacts,
    forward: f32,
) -> bool {
    let forward_before = start.forward0 > CLIP as f32;
    if start.shift0 || keys.back || out.item_use.slows() {
        out.sprint_timer = 0;
    }
    let crawling = out.pose == Pose::Swimming && !out.body.in_water;
    let allowed = !out.effects.blindness && (facts.fed || out.may_fly);
    let moving = forward > CLIP as f32;
    let wading = out.body.in_water && !out.body.eyes_in_water;
    let mut sprint = start.sprint0;
    let may_start = !sprint
        && moving
        && allowed
        && !out.item_use.slows()
        && !out.crouching
        && !crawling
        && !wading;
    if may_start {
        if !forward_before {
            if out.sprint_timer > 0 {
                sprint = true;
            } else {
                out.sprint_timer = facts.sprint_window;
            }
        }
        if keys.sprint {
            sprint = true;
        }
    }
    if sprint {
        if out.swimming {
            if !allowed || !moving || out.item_use.slows() {
                sprint = false;
            }
        } else {
            let blocked =
                start.body.flags.horizontal_collision && !start.body.flags.minor_collision;
            if !allowed || !moving || blocked || wading {
                sprint = false;
            }
        }
    }
    sprint
}

fn flight_state(
    start: &PlayerState,
    out: &mut PlayerState,
    keys: &Keys,
    facts: &PlayerFacts,
) -> bool {
    if facts.spectator {
        return true;
    }
    let mut flight = start.flight0;
    let pressed = keys.jump && !start.jump0 && !keys.auto_jump;
    let may_toggle = out.may_fly && !out.swimming && (!facts.passenger || facts.vehicle_takes_jump);
    if may_toggle && pressed {
        if out.jump_timer > 0 {
            flight = !flight;
            out.jump_timer = 0;
        } else {
            out.jump_timer = FLIGHT_WINDOW;
        }
    }
    flight
}

fn collides_in<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    state: &PlayerState,
    pose: Pose,
    scratch: &mut Scratch,
) -> bool {
    let dimensions = state.attributes.player_dimensions(pose);
    pose_box_collides(view, &state.query_entity(), dimensions, scratch)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Keys {
    pub forward: bool,
    pub back: bool,
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub shift: bool,
    pub sprint: bool,
    pub auto_jump: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlayerFacts {
    pub spectator: bool,
    pub passenger: bool,
    pub vehicle_takes_jump: bool,
    pub sleeping: bool,
    pub fall_flying: bool,
    pub spin_attack: bool,
    pub fed: bool,
    pub sprint_window: u8,
    pub ultrawarm: bool,
}

impl Default for PlayerFacts {
    fn default() -> Self {
        Self {
            spectator: false,
            passenger: false,
            vehicle_takes_jump: false,
            sleeping: false,
            fall_flying: false,
            spin_attack: false,
            fed: true,
            sprint_window: 7,
            ultrawarm: false,
        }
    }
}

const PUSH_SPEED: f64 = 0.1;

const FACES: [Face; 4] = [Face::West, Face::East, Face::North, Face::South];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    West,
    East,
    North,
    South,
}

impl Face {
    fn neighbour(self, cell: BlockPos) -> BlockPos {
        match self {
            Face::West => BlockPos::new(cell.x.saturating_sub(1), cell.y, cell.z),
            Face::East => BlockPos::new(cell.x.saturating_add(1), cell.y, cell.z),
            Face::North => BlockPos::new(cell.x, cell.y, cell.z.saturating_sub(1)),
            Face::South => BlockPos::new(cell.x, cell.y, cell.z.saturating_add(1)),
        }
    }

    fn distance(self, cell: BlockPos, point: DVec3) -> f64 {
        match self {
            Face::West => point.x - f64::from(cell.x),
            Face::East => 1.0 - (point.x - f64::from(cell.x)),
            Face::North => point.z - f64::from(cell.z),
            Face::South => 1.0 - (point.z - f64::from(cell.z)),
        }
    }

    fn push(self, velocity: &mut DVec3) {
        match self {
            Face::West => velocity.x = -PUSH_SPEED,
            Face::East => velocity.x = PUSH_SPEED,
            Face::North => velocity.z = -PUSH_SPEED,
            Face::South => velocity.z = PUSH_SPEED,
        }
    }
}

fn push_out_of_blocks<W: CollisionWorld>(
    world: &W,
    table: &CollisionTable,
    state: &mut PlayerState,
) {
    let dimensions = state.attributes.player_dimensions(state.pose);
    let bounds = Aabb::of_body(state.body.position, dimensions.width, dimensions.height);
    let reach = f64::from(dimensions.width) * 0.35;
    let position = state.body.position;
    let entity = state.query_entity();
    let context = ShapeContext {
        entity: &entity,
        feet: position.y,
        variant: QueryVariant::Collision,
    };
    let column = Column {
        world,
        table,
        context: &context,
        min_y: bounds.min.y,
        max_y: bounds.max.y,
    };
    for (offset_x, offset_z) in [
        (-reach, reach),
        (-reach, -reach),
        (reach, -reach),
        (reach, reach),
    ] {
        let point = DVec3::new(position.x + offset_x, position.y, position.z + offset_z);
        let cell = block_at(point);
        if !column.blocked(cell) {
            continue;
        }
        let mut nearest: Option<(Face, f64)> = None;
        for face in FACES {
            if column.blocked(face.neighbour(cell)) {
                continue;
            }
            let distance = face.distance(cell, point);
            if nearest.is_none_or(|(_, best)| distance < best) {
                nearest = Some((face, distance));
            }
        }
        if let Some((face, _)) = nearest {
            face.push(&mut state.body.velocity);
        }
    }
}

struct Column<'a, W> {
    world: &'a W,
    table: &'a CollisionTable,
    context: &'a ShapeContext<'a>,
    min_y: f64,
    max_y: f64,
}

impl<W: CollisionWorld> Column<'_, W> {
    fn blocked(&self, cell: BlockPos) -> bool {
        let column = Aabb::new(
            DVec3::new(f64::from(cell.x), self.min_y, f64::from(cell.z)),
            DVec3::new(f64::from(cell.x) + 1.0, self.max_y, f64::from(cell.z) + 1.0),
        )
        .deflate(COLLISION);
        (floor_block(column.min.y)..=floor_block(column.max.y)).any(|y| {
            let at = BlockPos::new(cell.x, y, cell.z);
            let data = self.table.state(state_at(self.world, at));
            data.flags.contains(BlockFlags::SUFFOCATES)
                && entity_shape(self.table, data, at, self.context).is_some_and(|shape| {
                    Collider::Block { shape, at }.intersects(self.table, &column)
                })
        })
    }
}
