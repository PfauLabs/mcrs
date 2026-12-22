use bevy_app::{App, Last, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Local, ResMut};
use bevy_math::{DVec3, IVec3, Vec3};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_support::SupportAndConnections;
use mcrs_minecraft_core::{Direction, Look};
use mcrs_minecraft_engine_block::{BlockRules, UseItemOnCheck};
use mcrs_minecraft_engine_bus::{PacketPayload, PacketTarget};
use mcrs_minecraft_engine_column_streams::ColumnStreams;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_item::HolderCommandsExt;
use mcrs_minecraft_engine_player_state::TeleportSync;
use mcrs_minecraft_engine_section::{RandomTickIndex, SectionIndex, Ticking, air_section};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_inventory_player::OFF_HAND;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::{Count, Kind};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundAcceptTeleportation, ServerboundUseItemOn,
};
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_registry_fixtures::test_item_table;
use mcrs_minecraft_server::{
    VanillaBlocksPlugin, VanillaEntityPhysicsPlugin, VanillaItemEntityPlugin,
};
use mcrs_minecraft_text::TextContent;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, SectionPos};

use crate::host_app::{self, PlayServer};
use crate::support::{
    Captured, Out, add_placing_plugins, capture, chats, placing_app_with, stone_items, ticks,
    write_block,
};

const PLACER: Uuid = Uuid::from_u128(1);
const STONE: Kind = Kind(1);

pub(super) struct Placer {
    pub(super) anchor: Entity,
    pub(super) player: Entity,
    pub(super) session: PlayerSession,
}

fn add_section(server: &mut PlayServer, dimension: Entity, pos: BlockPos) {
    let section_pos = SectionPos::from(pos);
    let world = server.world();
    if world
        .get::<SectionIndex>(dimension)
        .unwrap()
        .blocks(section_pos)
        .is_some()
    {
        return;
    }
    let section = world.spawn((section_pos, InDimension(dimension))).id();
    let mut random_ticks = world.remove_resource::<RandomTickIndex>();
    let mut index = world.get_mut::<SectionIndex>(dimension).unwrap();
    index.insert(section_pos, section);
    index.land(
        section_pos,
        section,
        air_section(),
        random_ticks.as_mut(),
        Ticking::Static,
    );
    if let Some(random_ticks) = random_ticks {
        world.insert_resource(random_ticks);
    }
}

pub(super) fn stone(server: &mut PlayServer) -> BlockStateId {
    server
        .world()
        .resource::<Blocks>()
        .default_state("minecraft:stone")
        .unwrap()
}

fn placing_app() -> App {
    let mut app = host_app::make_host_app();
    app.insert_resource(stone_items());
    add_placing_plugins(&mut app);
    app
}

pub(super) fn placer_beside(
    ground: impl Fn(&DimensionTypeConfig) -> BlockPos,
) -> (PlayServer, Placer, BlockPos) {
    placer_in(placing_app(), ground)
}

pub(super) fn placer_in(
    app: App,
    ground: impl Fn(&DimensionTypeConfig) -> BlockPos,
) -> (PlayServer, Placer, BlockPos) {
    let mut server = PlayServer::start(app, &[], 0);
    let sub_app = host_app::sub_app(&mut server.app, server.dim);
    sub_app.init_resource::<Captured>();
    sub_app.add_systems(Last, capture);
    let (anchor, _) = server.join(PLACER, "Placer");
    server.load(anchor);
    let session = server.session_of(anchor).unwrap();
    let player = server.player(anchor);
    let world = server.world();
    world.get_mut::<PlayerGameMode>(player).unwrap().0 = GameMode::Creative;
    let dimension = world.get::<InDimension>(player).unwrap().0;
    let ground = ground(world.get(dimension).unwrap());
    world
        .entity_mut(dimension)
        .insert(ColumnStreams::subscribed_to([ColumnPos::from(ground)]));
    add_section(&mut server, dimension, ground);
    let state = stone(&mut server);
    write_block(
        &mut server,
        dimension,
        ground,
        state,
        BlockUpdateFlags::all(),
    );
    ticks(&mut server, 2);
    let world = server.world();
    world
        .commands()
        .entity(player)
        .give(ItemStack::new(STONE, Count::new(64).unwrap()));
    world.flush();
    let placer = Placer {
        anchor,
        player,
        session,
    };
    move_to(
        &mut server,
        &placer,
        ground.as_dvec3() + DVec3::new(0.5, 0.0, -1.5),
    );
    (server, placer, ground)
}

fn move_to(server: &mut PlayServer, placer: &Placer, to: DVec3) {
    server
        .world()
        .get_mut::<Transform>(placer.player)
        .unwrap()
        .translation = to;
    ticks(server, 2);
    let id = server
        .world()
        .get::<TeleportSync>(placer.player)
        .and_then(|teleport| teleport.pending())
        .map(|pending| pending.id)
        .unwrap();
    server.queue(
        placer.anchor,
        &ServerboundAcceptTeleportation {
            teleport_id: VarInt(id),
            position: to.into(),
            look: Look::default(),
        },
    );
    ticks(server, 2);
}

pub(super) fn use_on(pos: BlockPos, face: Direction, sequence: i32) -> ServerboundUseItemOn {
    let cursor = Vec3::splat(0.5) + face.normal().as_vec3() * 0.5;
    ServerboundUseItemOn {
        hand: Hand::Main,
        block_pos: pos,
        face,
        cursor_x: cursor.x,
        cursor_y: cursor.y,
        cursor_z: cursor.z,
        inside_block: false,
        world_border_hit: false,
        sequence: VarInt(sequence),
    }
}

fn describe(payload: &PacketPayload) -> Option<String> {
    match payload {
        PacketPayload::BlockUpdate(update) => Some(format!(
            "block_update {} {}",
            update.block_pos.y, update.block_state_id.0
        )),
        PacketPayload::SystemChat(chat) => {
            let text = chats(std::slice::from_ref(payload)).pop()?;
            let TextContent::Translate { translate, .. } = &text.content else {
                return None;
            };
            Some(format!("system_chat {translate} overlay {}", chat.overlay))
        }
        _ => None,
    }
}

pub(super) struct Answer {
    pub(super) placer: Vec<String>,
    pub(super) watcher: Vec<String>,
}

pub(super) fn send(
    server: &mut PlayServer,
    placer: &Placer,
    packet: &ServerboundUseItemOn,
) -> Answer {
    server.queue(placer.anchor, packet);
    let out = ticks(server, 2);
    let placer_gets = |out: &Out| match out {
        Out::Packet(packet) if matches!(packet.target, PacketTarget::SinglePlayer(target) if target == placer.session) => {
            describe(&packet.data)
        }
        Out::Change(change) if change.except != Some(placer.session) => describe(&change.payload),
        Out::Ack(ack) if ack.session == placer.session => Some(format!("ack {}", ack.sequence)),
        _ => None,
    };
    Answer {
        placer: out.iter().filter_map(placer_gets).collect(),
        watcher: watched_in(&out),
    }
}

fn watched_in(out: &[Out]) -> Vec<String> {
    out.iter()
        .filter_map(|out| match out {
            Out::Change(change) => describe(&change.payload),
            _ => None,
        })
        .collect()
}

pub(super) fn on_the_ground(_: &DimensionTypeConfig) -> BlockPos {
    BlockPos::new(10, 64, 8)
}

#[test]
fn plc_pla_001_a_creative_placer_gets_the_refresh_the_new_state_and_then_the_ack() {
    let (mut server, placer, ground) = placer_beside(on_the_ground);
    let stone = stone(&mut server).number();

    let answer = send(&mut server, &placer, &use_on(ground, Direction::Up, 7));

    assert_eq!(
        answer.placer,
        [
            format!("block_update 64 {stone}"),
            format!("block_update 65 {stone}"),
            format!("block_update 65 {stone}"),
            "ack 7".to_owned(),
        ]
    );
    assert_eq!(answer.watcher, [format!("block_update 65 {stone}")]);
}

#[test]
fn plc_hgt_001_a_click_above_the_height_limit_gets_the_message_and_then_the_ack() {
    let top = |config: &DimensionTypeConfig| {
        BlockPos::new(10, config.min_y + config.height as i32 - 1, 8)
    };
    let (mut server, placer, ground) = placer_beside(top);
    let above = ground + IVec3::Y;

    let answer = send(&mut server, &placer, &use_on(above, Direction::Up, 3));

    assert_eq!(
        answer.placer,
        ["system_chat build.tooHigh overlay true", "ack 3"]
    );
    assert_eq!(answer.watcher, Vec::<String>::new());
}

#[test]
fn plc_hgt_004_an_igniter_above_the_height_limit_gets_the_message() {
    let top = |config: &DimensionTypeConfig| {
        BlockPos::new(10, config.min_y + config.height as i32 - 1, 8)
    };
    for item in [Item::FlintAndSteel, Item::FireCharge] {
        let (mut server, placer, ground) = placer_beside(top);
        let world = server.world();
        let stack = world.get::<Slots>(placer.player).unwrap().get(0).unwrap();
        world.entity_mut(stack).insert(Kind(item.id().number()));

        let answer = send(
            &mut server,
            &placer,
            &use_on(ground + IVec3::Y, Direction::Up, 3),
        );

        assert_eq!(
            answer.placer,
            ["system_chat build.tooHigh overlay true", "ack 3"],
            "{item:?}"
        );
    }
}

#[test]
fn plc_hgt_002_stone_at_the_top_refreshes_with_void_air_above_it() {
    let top = |config: &DimensionTypeConfig| {
        BlockPos::new(10, config.min_y + config.height as i32 - 1, 8)
    };
    let (mut server, placer, ground) = placer_beside(top);
    let stone = stone(&mut server).number();
    let void_air = server
        .world()
        .resource::<Blocks>()
        .default_state("minecraft:void_air")
        .unwrap()
        .number();

    let answer = send(&mut server, &placer, &use_on(ground, Direction::Up, 4));

    assert_eq!(
        answer.placer,
        [
            "system_chat build.tooHigh overlay true".to_owned(),
            format!("block_update {} {stone}", ground.y),
            format!("block_update {} {void_air}", ground.y + 1),
            "ack 4".to_owned(),
        ]
    );
    assert_eq!(answer.watcher, Vec::<String>::new());
}

fn assert_refused_with_a_refresh(answer: &Answer, stone: u16, sequence: i32) {
    assert_eq!(
        answer.placer,
        [
            format!("block_update 64 {stone}"),
            "block_update 65 0".to_owned(),
            format!("ack {sequence}"),
        ]
    );
    assert_eq!(answer.watcher, Vec::<String>::new());
}

#[test]
fn plc_ent_002_the_placer_blocks_a_block_in_its_own_box() {
    let (mut server, placer, ground) = placer_beside(on_the_ground);
    let stone = stone(&mut server).number();
    move_to(
        &mut server,
        &placer,
        (ground + IVec3::Y).as_dvec3() + DVec3::new(0.5, 0.0, 0.5),
    );

    let answer = send(&mut server, &placer, &use_on(ground, Direction::Up, 9));

    assert_refused_with_a_refresh(&answer, stone, 9);
}

#[test]
fn plc_tel_001_an_open_teleport_refuses_with_a_refresh() {
    let (mut server, placer, ground) = placer_beside(on_the_ground);
    let stone = stone(&mut server).number();
    server
        .world()
        .get_mut::<Transform>(placer.player)
        .unwrap()
        .translation = ground.as_dvec3() + DVec3::new(0.5, 0.0, -2.5);
    ticks(&mut server, 2);

    let answer = send(&mut server, &placer, &use_on(ground, Direction::Up, 11));

    assert_refused_with_a_refresh(&answer, stone, 11);
}

#[test]
fn plc_tck_005_a_place_that_no_block_rules_write_is_answered_as_refused() {
    let (mut server, placer, ground) = placer_beside(on_the_ground);
    let stone = stone(&mut server).number();
    host_app::sub_app(&mut server.app, server.dim)
        .world_mut()
        .remove_resource::<BlockRules<SupportAndConnections>>();

    let answer = send(&mut server, &placer, &use_on(ground, Direction::Up, 5));

    assert_refused_with_a_refresh(&answer, stone, 5);
}

#[test]
fn plc_inv_006_a_survival_placer_spends_its_last_block_once() {
    let (mut server, placer, ground) = placer_beside(on_the_ground);
    let stone = stone(&mut server).number();
    let world = server.world();
    world.get_mut::<PlayerGameMode>(placer.player).unwrap().0 = GameMode::Survival;
    let stack = world.get::<Slots>(placer.player).unwrap().get(0).unwrap();
    world.entity_mut(stack).insert(Count::new(1).unwrap());
    let above = ground + IVec3::Y;
    server.queue(placer.anchor, &use_on(ground, Direction::Up, 1));

    let answer = send(&mut server, &placer, &use_on(above, Direction::Up, 2));

    assert_eq!(
        answer.watcher,
        [format!("block_update 65 {stone}")],
        "only the first request places"
    );
    assert_eq!(
        server.world().get::<Slots>(placer.player).unwrap().get(0),
        None
    );
}

#[test]
fn plc_tck_007_two_placements_refused_at_their_turn_return_both_items_to_the_hand_slot() {
    let (mut server, placer, ground) = placer_beside(on_the_ground);
    let world = server.world();
    world.get_mut::<PlayerGameMode>(placer.player).unwrap().0 = GameMode::Survival;
    let stack = world.get::<Slots>(placer.player).unwrap().get(0).unwrap();
    world.entity_mut(stack).insert(Count::new(2).unwrap());
    move_to(
        &mut server,
        &placer,
        (ground + IVec3::Y).as_dvec3() + DVec3::new(0.5, 0.0, 0.5),
    );
    server.queue(placer.anchor, &use_on(ground, Direction::Up, 1));

    send(&mut server, &placer, &use_on(ground, Direction::Up, 2));

    let world = server.world();
    let held = world
        .get::<Slots>(placer.player)
        .unwrap()
        .get(0)
        .expect("the hand slot holds the returned items");
    assert_eq!(world.get::<Count>(held).copied(), Count::new(2));
}

#[test]
fn plc_sup_001_a_poppy_is_placed_only_where_it_can_stay() {
    let (mut server, placer, ground) =
        placer_in(placing_app_with(test_item_table()), on_the_ground);
    let stone = stone(&mut server).number();
    let blocks = server.world().resource::<Blocks>();
    let dirt = blocks.default_state("minecraft:dirt").unwrap();
    let poppy = blocks.default_state("minecraft:poppy").unwrap().number();
    let world = server.world();
    let stack = world.get::<Slots>(placer.player).unwrap().get(0).unwrap();
    world
        .entity_mut(stack)
        .insert(Kind(Item::Poppy.id().number()));

    let refused = send(&mut server, &placer, &use_on(ground, Direction::Up, 3));
    assert_refused_with_a_refresh(&refused, stone, 3);

    let dimension = server.world().get::<InDimension>(placer.player).unwrap().0;
    write_block(
        &mut server,
        dimension,
        ground,
        dirt,
        BlockUpdateFlags::all(),
    );
    ticks(&mut server, 2);
    let placed = send(&mut server, &placer, &use_on(ground, Direction::Up, 4));
    assert_eq!(placed.watcher, [format!("block_update 65 {poppy}")]);
}

#[test]
fn plc_rep_001_a_server_without_the_placement_plugin_places_nothing() {
    let mut app = host_app::make_host_app();
    app.insert_resource(stone_items());
    app.add_plugins((
        VanillaBlocksPlugin::default(),
        VanillaEntityPhysicsPlugin,
        VanillaItemEntityPlugin,
    ));
    let (mut server, placer, ground) = placer_in(app, on_the_ground);
    let dimension = server.world().get::<InDimension>(placer.player).unwrap().0;
    let above = ground.offset(0, 1, 0);

    let answer = send(&mut server, &placer, &use_on(ground, Direction::Up, 1));

    assert!(answer.watcher.is_empty());
    let air = super::block_support::block_at(&mut server, dimension, above);
    assert_eq!(air, BlockStateId::AIR);
}

#[derive(Resource, Default)]
struct CheckedHands(Vec<Hand>);

fn claim_first(
    mut check: On<UseItemOnCheck>,
    mut hands: ResMut<CheckedHands>,
    mut done: Local<bool>,
) {
    hands.0.push(check.request().hand);
    if !*done {
        *done = check.event_mut().claim();
    }
}

#[derive(Clone)]
struct ClaimFirst;

impl Plugin for ClaimFirst {
    fn build(&self, app: &mut App) {
        app.init_resource::<CheckedHands>();
        app.add_observer(claim_first);
    }
}

fn claiming_app() -> App {
    let mut app = placing_app();
    app.add_dimension_plugin(ClaimFirst);
    app
}

#[test]
fn a_claim_stops_only_the_claimed_click() {
    for (case, face, placed_y) in [
        ("a click with the same fields", Direction::Up, 65),
        ("a click on another face", Direction::East, 64),
    ] {
        let (mut server, placer, ground) = placer_in(claiming_app(), on_the_ground);
        let stone = stone(&mut server).number();
        let world = server.world();
        world.get_mut::<PlayerGameMode>(placer.player).unwrap().0 = GameMode::Survival;
        let stack = world.get::<Slots>(placer.player).unwrap().get(0).unwrap();
        world.entity_mut(stack).insert(Count::new(2).unwrap());

        server.queue(placer.anchor, &use_on(ground, Direction::Up, 0));
        let answer = send(&mut server, &placer, &use_on(ground, face, 0));

        assert_eq!(
            answer.watcher,
            [format!("block_update {placed_y} {stone}")],
            "{case}"
        );
        let world = server.world();
        let held = world.get::<Slots>(placer.player).unwrap().get(0).unwrap();
        assert_eq!(world.get::<Count>(held).copied(), Count::new(1), "{case}");
    }
}

#[test]
fn plc_hnd_006_a_claim_of_the_main_hand_covers_the_off_hand_of_the_same_click() {
    const MAIN: Hand = Hand::Main;
    const OFF: Hand = Hand::Off;
    for (case, requests, checked, placed) in [
        (
            "an empty main hand",
            &[(MAIN, 1, false), (OFF, 2, false)][..],
            &[MAIN][..],
            false,
        ),
        (
            "an item in the main hand",
            &[(MAIN, 1, false), (OFF, 3, false)],
            &[MAIN],
            false,
        ),
        (
            "the off hand in a later tick",
            &[(MAIN, 1, true), (OFF, 3, false)],
            &[MAIN],
            false,
        ),
        (
            "the off hand of the next click",
            &[
                (MAIN, 1, false),
                (OFF, 3, false),
                (MAIN, 4, false),
                (OFF, 5, false),
            ],
            &[MAIN, MAIN, OFF],
            true,
        ),
    ] {
        let (mut server, placer, ground) = placer_in(claiming_app(), on_the_ground);
        let stone = stone(&mut server).number();
        let world = server.world();
        let mut inventory = vec![None; world.get::<Slots>(placer.player).unwrap().len()];
        inventory[usize::from(OFF_HAND)] = Some(ItemStack::new(STONE, Count::new(64).unwrap()));
        world
            .commands()
            .entity(placer.player)
            .load_inventory(inventory);
        world.flush();

        let mut watched = Vec::new();
        for &(hand, sequence, tick_ends) in requests {
            let request = ServerboundUseItemOn {
                hand,
                ..use_on(ground, Direction::Up, sequence)
            };
            if tick_ends {
                watched.extend(send(&mut server, &placer, &request).watcher);
            } else {
                server.queue(placer.anchor, &request);
            }
        }
        watched.extend(watched_in(&ticks(&mut server, 2)));

        let expected: Vec<String> = placed
            .then(|| format!("block_update 65 {stone}"))
            .into_iter()
            .collect();
        assert_eq!(watched, expected, "{case}");
        let hands = &server.world().resource::<CheckedHands>().0;
        assert_eq!(hands, checked, "{case}");
    }
}

#[test]
fn a_click_out_of_reach_cannot_be_claimed() {
    let (mut server, placer, ground) = placer_in(claiming_app(), on_the_ground);
    let far = ground + IVec3::new(0, 0, 1000);

    server.queue(placer.anchor, &use_on(far, Direction::Up, 1));
    let answer = send(&mut server, &placer, &use_on(ground, Direction::Up, 2));

    assert_eq!(
        answer.watcher,
        Vec::<String>::new(),
        "the claim goes to the second click"
    );
}

#[test]
fn a_claimed_click_at_the_height_limit_gets_the_refresh_and_no_message() {
    let top = |config: &DimensionTypeConfig| {
        BlockPos::new(10, config.min_y + config.height as i32 - 1, 8)
    };
    let (mut server, placer, ground) = placer_in(claiming_app(), top);
    let stone = stone(&mut server).number();
    let void_air = server
        .world()
        .resource::<Blocks>()
        .default_state("minecraft:void_air")
        .unwrap()
        .number();

    let answer = send(&mut server, &placer, &use_on(ground, Direction::Up, 4));

    assert_eq!(
        answer.placer,
        [
            format!("block_update {} {stone}", ground.y),
            format!("block_update {} {void_air}", ground.y + 1),
            "ack 4".to_owned(),
        ]
    );
}
