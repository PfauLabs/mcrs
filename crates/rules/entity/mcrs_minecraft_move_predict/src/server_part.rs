use glam::DVec3;
use mcrs_minecraft_entity_key::KeyedStream;

use mcrs_minecraft_collision_query::EntityColliders;
use mcrs_minecraft_collision_query::PushOutcome;
use mcrs_minecraft_collision_query::PushRow;
use mcrs_minecraft_collision_query::PushRules;
use mcrs_minecraft_collision_query::Scratch;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_query::push_entity;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_entity_tick::BlockAction;
use mcrs_minecraft_entity_tick::MovePath;
use mcrs_minecraft_entity_tick::Mover;
use mcrs_minecraft_entity_tick::Side;
use mcrs_minecraft_entity_tick::block_effects;
use mcrs_minecraft_entity_tick::block_effects::EffectContext;
use mcrs_minecraft_entity_tick::jump;
use mcrs_minecraft_motion_state::StuckIgnore;
use mcrs_minecraft_player_motion_state::PlayerState;
use mcrs_minecraft_player_tick::player_mover;
use mcrs_minecraft_player_tick::zero_small_speeds;

const DECAY: f64 = 0.98;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ServerCopy<'a> {
    pub start: DVec3,
    pub row: &'a PushRow,
    pub rules: PushRules,
    pub stream: KeyedStream,
}

pub fn server_part<B: EntityColliders, W: CollisionWorld>(
    view: View<'_, W, B>,
    state: &mut PlayerState,
    copy: &ServerCopy<'_>,
    actions: &mut Vec<BlockAction>,
    scratch: &mut Scratch,
) -> PushOutcome {
    let row = copy.row;
    state.body.velocity *= DECAY;
    zero_small_speeds(&mut state.body.velocity);
    let mover = Mover {
        shift: state.shift0,
        keeps_to_edges: !state.flight0,
        ..player_mover(row.key, Side::Server { authority: false }, state)
    };
    let context = EffectContext {
        mover: &mover,
        stuck_ignore: StuckIgnore::None,
        powder_snow_needs_inside: true,
        path: MovePath {
            start: copy.start,
            end: state.body.position,
        },
        dy: 0.0,
        flying: state.flight0,
        updates_fall: false,
        weaving: state.effects.weaving,
    };
    let mut body = state.body;
    block_effects::apply(view, &context, &mut body, None, actions);
    state.body = body;
    push_entity(
        view.colliders,
        row,
        &copy.rules,
        &copy.stream,
        &mut state.body.velocity,
        scratch,
    )
}

pub fn server_jump<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    state: &mut PlayerState,
    yaw: f32,
) {
    let mut body = state.body;
    let attributes = &state.attributes;
    let sprint_yaw = state.sprint0.then_some(yaw);
    jump(
        view,
        &mut body,
        attributes.jump_strength,
        state.effects.jump_boost,
        sprint_yaw,
    );
    state.body = body;
}
