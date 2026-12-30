use glam::DVec3;
use mcrs_minecraft_collision_query::NoEntities;
use mcrs_minecraft_collision_query::PushFlags;
use mcrs_minecraft_collision_query::PushRow;
use mcrs_minecraft_collision_query::PushRules;
use mcrs_minecraft_collision_query::Scratch;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_entity_key::KeyedStream;
use mcrs_minecraft_entity_tick::Side;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_move_predict::ServerCopy;
use mcrs_minecraft_move_predict::server_part;
use mcrs_minecraft_physics_fixtures::TestFixture;
use mcrs_minecraft_player_motion_state::PlayerState;
use mcrs_minecraft_player_tick::Keys;
use mcrs_minecraft_player_tick::PlayerInput;
use mcrs_minecraft_player_tick::tick_player;
use mcrs_voxel::BlockPos;

fn on_stone() -> TestFixture {
    let mut fixture = TestFixture::new();
    fixture.world.fill(
        BlockPos::new(-32, 0, -32),
        BlockPos::new(32, 0, 32),
        fixture.blocks.stone,
    );
    fixture
}

fn settled(fixture: &mut TestFixture) -> PlayerState {
    let mut state = PlayerState::new(DVec3::new(0.5, 1.0, 0.5));
    for _ in 0..3 {
        let input = PlayerInput {
            keys: Keys::default(),
            rotation: OrientationState::facing(0.0, 0.0),
            ..PlayerInput::default()
        };
        let mut out = PlayerState::default();
        fixture.actions.clear();
        tick_player(
            View::new(&fixture.world, &NoEntities, &fixture.tables),
            Side::OwnClient,
            &state,
            &input,
            &mut out,
            &mut fixture.actions,
            &mut fixture.scratch,
        );
        state = out;
    }
    state
}

#[test]
fn cmp_023_the_server_copy_decays_before_the_cutoff() {
    let mut fixture = on_stone();
    let mut state = settled(&mut fixture);
    let row = PushRow {
        position: state.body.position,
        previous: state.body.position,
        height: 1.8,
        flags: PushFlags::PUSHABLE | PushFlags::PLAYER,
        ..TestFixture::mob(0, 0.0, 0.0)
    };
    let copy = ServerCopy {
        start: state.body.position,
        row: &row,
        rules: PushRules::default(),
        stream: KeyedStream::new(&row.key, 1),
    };
    state.body.velocity = DVec3::new(0.003, 0.0, 0.0);
    let view = fixture.view();
    server_part(
        view,
        &mut state,
        &copy,
        &mut Vec::new(),
        &mut Scratch::new(),
    );
    assert_eq!(state.body.velocity.x, 0.0);
    state.body.velocity = DVec3::new(0.1, 0.0, 0.0);
    server_part(
        view,
        &mut state,
        &copy,
        &mut Vec::new(),
        &mut Scratch::new(),
    );
    assert_eq!(state.body.velocity.x, 0.1 * 0.98);
}
