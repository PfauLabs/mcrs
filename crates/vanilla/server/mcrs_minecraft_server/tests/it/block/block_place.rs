use bevy_app::{App, Last};
use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_math::{DVec3, IVec3, Vec3};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_support::SupportAndConnections;
use mcrs_minecraft_core::{Direction, Look};
use mcrs_minecraft_engine_block::BlockRules;
use mcrs_minecraft_engine_bus::{ColumnAudience, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_column_streams::ColumnStreams;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_item::{HolderCommandsExt, Stacks};
use mcrs_minecraft_engine_item_use::{ItemCooldowns, UseItemCheck, UseItemClaim};
use mcrs_minecraft_engine_player_state::TeleportSync;
use mcrs_minecraft_engine_section::{RandomTickIndex, SectionIndex, Ticking, air_section};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_game_mode::GameMode;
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
    Captured, Out, WATCHER, add_placing_plugins, capture, chats, hears, placing_app_with,
    rows_hold, run_case, stone_items, ticks, write_block,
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
    server.leave_missing_columns_unanswered(server.dim);
    let sub_app = host_app::sub_app(&mut server.app, server.dim);
    sub_app.init_resource::<Captured>();
    sub_app.add_systems(Last, capture);
    let (anchor, _) = server.join(PLACER, "Placer");
    server.load(anchor);
    let session = server.session_of(anchor).unwrap();
    let player = server.player(anchor);
    server.set_game_mode(player, GameMode::Creative);
    let world = server.world();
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

struct Answer {
    placer: Vec<String>,
    watcher: Vec<String>,
}

fn send(server: &mut PlayServer, placer: &Placer, packet: &ServerboundUseItemOn) -> Answer {
    server.queue(placer.anchor, packet);
    let out = ticks(server, 2);
    let placer_gets = |out: &Out| match out {
        Out::Packet(packet) if matches!(packet.target, PacketTarget::SinglePlayer(target) if target == placer.session) => {
            describe(&packet.data)
        }
        Out::Change(change) if hears(placer.session, change) => describe(&change.payload),
        Out::Ack(ack) if ack.session == placer.session => Some(format!("ack {}", ack.sequence)),
        _ => None,
    };
    let watcher_gets = |out: &Out| match out {
        Out::Change(change) if hears(WATCHER, change) => describe(&change.payload),
        _ => None,
    };
    Answer {
        placer: out.iter().filter_map(placer_gets).collect(),
        watcher: out.iter().filter_map(watcher_gets).collect(),
    }
}

pub(super) fn on_the_ground(_: &DimensionTypeConfig) -> BlockPos {
    BlockPos::new(10, 64, 8)
}

fn at_the_top(config: &DimensionTypeConfig) -> BlockPos {
    BlockPos::new(10, config.min_y + config.height as i32 - 1, 8)
}

#[test]
fn a_write_reaches_the_holders_only_when_its_flags_name_the_clients() {
    let cases = [
        (BlockUpdateFlags::CLIENTS, ColumnAudience::Everyone),
        (BlockUpdateFlags::empty(), ColumnAudience::Newcomers),
    ];
    for (flags, audience) in cases {
        let (mut server, placer, ground) = placer_beside(|_| BlockPos::new(8, 64, 8));
        let dimension = server.world().get::<InDimension>(placer.player).unwrap().0;
        write_block(&mut server, dimension, ground, BlockStateId::AIR, flags);
        let heard: Vec<ColumnAudience> = ticks(&mut server, 2)
            .iter()
            .filter_map(|out| match out {
                Out::Change(change) if matches!(change.payload, PacketPayload::BlockUpdate(_)) => {
                    Some(change.audience)
                }
                _ => None,
            })
            .collect();
        assert_eq!(heard, [audience], "{flags:?}");
    }
}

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

fn plc_hgt_001_a_click_above_the_height_limit_gets_the_message_and_then_the_ack() {
    let (mut server, placer, ground) = placer_beside(at_the_top);
    let above = ground + IVec3::Y;

    let answer = send(&mut server, &placer, &use_on(above, Direction::Up, 3));

    assert_eq!(
        answer.placer,
        ["system_chat build.tooHigh overlay true", "ack 3"]
    );
    assert_eq!(answer.watcher, Vec::<String>::new());
}

fn plc_hgt_002_stone_at_the_top_refreshes_with_void_air_above_it() {
    let (mut server, placer, ground) = placer_beside(at_the_top);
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

fn plc_tck_005_a_place_that_no_block_rules_write_is_answered_as_refused() {
    let (mut server, placer, ground) = placer_beside(on_the_ground);
    let stone = stone(&mut server).number();
    host_app::sub_app(&mut server.app, server.dim)
        .world_mut()
        .remove_resource::<BlockRules<SupportAndConnections>>();

    let answer = send(&mut server, &placer, &use_on(ground, Direction::Up, 5));

    assert_refused_with_a_refresh(&answer, stone, 5);
}

fn plc_inv_006_a_survival_placer_spends_its_last_block_once() {
    let (mut server, placer, ground) = placer_beside(on_the_ground);
    let stone = stone(&mut server).number();
    server.set_game_mode(placer.player, GameMode::Survival);
    let world = server.world();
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

fn plc_tck_007_two_placements_refused_at_their_turn_return_both_items_to_the_hand_slot() {
    let (mut server, placer, ground) = placer_beside(on_the_ground);
    server.set_game_mode(placer.player, GameMode::Survival);
    let world = server.world();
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

fn itu_evt_004_a_claim_of_the_main_hand_keeps_the_block_of_the_off_hand() {
    let off = usize::from(OFF_HAND);
    for (claims, left) in [(false, 4), (true, 5)] {
        let mut app = placing_app_with(test_item_table());
        app.add_dimension_plugin(move |app: &mut App| {
            app.add_observer(move |mut claim: On<UseItemClaim>| {
                if claims && claim.request().hand == Hand::Main {
                    assert!(claim.event_mut().claim());
                }
            });
        });
        let (mut server, placer, ground) = placer_in(app, on_the_ground);
        server.set_game_mode(placer.player, GameMode::Survival);
        let stone = stone(&mut server).number();
        let dirt = server
            .world()
            .resource::<Blocks>()
            .default_state_of(Block::Dirt.id())
            .number();
        let world = server.world();
        let mut slots = vec![None; world.get::<Slots>(placer.player).unwrap().len()];
        for (slot, item, count) in [(0, Item::Stick, 1), (off, Item::Dirt, 5)] {
            let count = Count::new(count).unwrap();
            slots[slot] = Some(ItemStack::new(Kind(item.id().number()), count));
        }
        world.commands().entity(placer.player).load_inventory(slots);
        world.flush();
        server.queue(placer.anchor, &use_on(ground, Direction::Up, 1));

        let answer = send(
            &mut server,
            &placer,
            &ServerboundUseItemOn {
                hand: Hand::Off,
                ..use_on(ground, Direction::Up, 2)
            },
        );

        let placed = if claims { 0 } else { dirt };
        let refresh = |target: u16| {
            [
                format!("block_update 64 {stone}"),
                format!("block_update 65 {target}"),
            ]
        };
        assert!(
            answer.placer.ends_with(&[String::from("ack 2")]),
            "{claims}: {:?}",
            answer.placer
        );
        assert_eq!(answer.placer[..2], refresh(placed), "{claims}");
        assert_eq!(answer.placer[2..4], refresh(placed), "{claims}");
        let world = server.world();
        let held = world.get::<Slots>(placer.player).unwrap().get(off).unwrap();
        assert_eq!(world.get::<Count>(held).copied(), Count::new(left));
    }
}

fn itu_ref_002_a_click_above_the_limit_tells_nothing_about_a_block_out_of_reach() {
    let (mut server, placer, ground) = placer_beside(on_the_ground);
    for _ in 0..20 {
        server.queue(placer.anchor, &use_on(ground, Direction::North, 1));
    }
    let far = ground + IVec3::Y * 14;
    server.queue(placer.anchor, &use_on(far, Direction::Up, 2));

    let answer = send(
        &mut server,
        &placer,
        &ServerboundUseItemOn {
            cursor_x: f32::NAN,
            ..use_on(far, Direction::Up, 3)
        },
    );

    let told: Vec<&String> = answer
        .placer
        .iter()
        .filter(|line| line.starts_with(&format!("block_update {}", far.y)))
        .collect();
    assert_eq!(told, [] as [&String; 0]);
}

fn hold_dirt(server: &mut PlayServer, placer: &Placer) {
    let world = server.world();
    let mut slots = vec![None; world.get::<Slots>(placer.player).unwrap().len()];
    let dirt = Kind(Item::Dirt.id().number());
    slots[0] = Some(ItemStack::new(dirt, Count::new(5).unwrap()));
    world.commands().entity(placer.player).load_inventory(slots);
    world.flush();
}

fn cool_the_hand(server: &mut PlayServer, placer: &Placer) {
    let world = server.world();
    let now = world.resource::<BirthClock>().0;
    let stack = world.get::<Slots>(placer.player).unwrap().get(0).unwrap();
    let mut cooldowns = ItemCooldowns::default();
    cooldowns.start(&Stacks::view_in(world, stack).unwrap(), now, 100);
    world.entity_mut(placer.player).insert(cooldowns);
}

fn plc_ref_001_a_spectator_and_an_item_with_a_cooldown_place_nothing() {
    let app = placing_app_with(test_item_table());
    let (mut server, placer, ground) = placer_in(app, on_the_ground);
    let stone = stone(&mut server).number();
    hold_dirt(&mut server, &placer);

    server.set_game_mode(placer.player, GameMode::Spectator);
    let answer = send(&mut server, &placer, &use_on(ground, Direction::Up, 1));
    assert_refused_with_a_refresh(&answer, stone, 1);

    server.set_game_mode(placer.player, GameMode::Creative);
    cool_the_hand(&mut server, &placer);
    let answer = send(&mut server, &placer, &use_on(ground, Direction::Up, 2));
    assert_refused_with_a_refresh(&answer, stone, 2);
}

fn plc_hgt_004_a_cooldown_or_a_plugin_keeps_the_message_of_the_height_limit_away() {
    let plugins: [(&str, fn(&mut App), bool); 3] = [
        ("no plugin", |_| {}, true),
        (
            "a denial",
            |app| {
                app.add_observer(|mut check: On<UseItemCheck>| check.event_mut().deny());
            },
            false,
        ),
        (
            "a claim",
            |app| {
                app.add_observer(|mut claim: On<UseItemClaim>| {
                    let _ = claim.event_mut().claim();
                });
            },
            false,
        ),
    ];
    let limit = String::from("system_chat build.tooHigh overlay true");
    for (name, plugin, told) in plugins {
        let mut app = placing_app_with(test_item_table());
        app.add_dimension_plugin(plugin);
        let (mut server, placer, ground) = placer_in(app, at_the_top);
        hold_dirt(&mut server, &placer);

        let warm = send(&mut server, &placer, &use_on(ground, Direction::Up, 1));
        assert_eq!(warm.placer.contains(&limit), told, "{name}");

        cool_the_hand(&mut server, &placer);
        let cold = send(&mut server, &placer, &use_on(ground, Direction::Up, 2));
        assert!(!cold.placer.contains(&limit), "{name}: {:?}", cold.placer);
        assert_eq!(cold.placer.len(), 3, "{name}: {:?}", cold.placer);
    }
}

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

#[test]
fn placement_answers() {
    let mut failed = Vec::new();
    run_case(
        &mut failed,
        plc_pla_001_a_creative_placer_gets_the_refresh_the_new_state_and_then_the_ack,
    );
    run_case(
        &mut failed,
        plc_hgt_001_a_click_above_the_height_limit_gets_the_message_and_then_the_ack,
    );
    run_case(
        &mut failed,
        plc_hgt_002_stone_at_the_top_refreshes_with_void_air_above_it,
    );
    run_case(
        &mut failed,
        plc_ent_002_the_placer_blocks_a_block_in_its_own_box,
    );
    run_case(
        &mut failed,
        plc_tel_001_an_open_teleport_refuses_with_a_refresh,
    );
    run_case(
        &mut failed,
        plc_tck_005_a_place_that_no_block_rules_write_is_answered_as_refused,
    );
    run_case(
        &mut failed,
        plc_inv_006_a_survival_placer_spends_its_last_block_once,
    );
    run_case(
        &mut failed,
        plc_tck_007_two_placements_refused_at_their_turn_return_both_items_to_the_hand_slot,
    );
    run_case(
        &mut failed,
        plc_sup_001_a_poppy_is_placed_only_where_it_can_stay,
    );
    run_case(
        &mut failed,
        itu_evt_004_a_claim_of_the_main_hand_keeps_the_block_of_the_off_hand,
    );
    run_case(
        &mut failed,
        itu_ref_002_a_click_above_the_limit_tells_nothing_about_a_block_out_of_reach,
    );
    run_case(
        &mut failed,
        plc_hgt_004_a_cooldown_or_a_plugin_keeps_the_message_of_the_height_limit_away,
    );
    run_case(
        &mut failed,
        plc_ref_001_a_spectator_and_an_item_with_a_cooldown_place_nothing,
    );
    run_case(
        &mut failed,
        plc_rep_001_a_server_without_the_placement_plugin_places_nothing,
    );
    rows_hold(failed);
}
