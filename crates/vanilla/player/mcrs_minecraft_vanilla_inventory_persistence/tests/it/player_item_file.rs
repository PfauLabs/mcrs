use crate::fixture::saved;
use crate::fixture::slotted;
use bevy_app::App;
use bevy_ecs::entity::Entity;
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_damage::Air;
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_dimension::{InDimension, WorldSave};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_health::HurtTimerCountPlugin;
use mcrs_minecraft_engine_item::ItemPlugin;
use mcrs_minecraft_engine_player_flow::PlayerPersistencePlugin;
use mcrs_minecraft_engine_player_flow::UnreadablePlayerDat;
use mcrs_minecraft_engine_player_flow::save_player;
use mcrs_minecraft_engine_player_state::{CarriedFileState, PlayerFileState, PlayerFood};
use mcrs_minecraft_engine_shared::{
    CaptureCause, PersistedRegistry, PersistedSnapshot, PlayerFlying,
};
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_player_file_fixtures::{load_player_file, temp_world_dir, test_profile};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::sorted;
use mcrs_minecraft_registry_fixtures::{test_item_table, test_registries};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::PlayerDat;
use mcrs_minecraft_save::read_player_dat;
use mcrs_minecraft_save::write_player_dat;
use mcrs_minecraft_vanilla_inventory_persistence::EnderItems;
use mcrs_minecraft_vanilla_inventory_persistence::InventoryPersistencePlugin;

const UUID: u128 = 0x1234;

fn app(dir: &std::path::Path) -> App {
    let mut app = App::new();
    app.insert_resource(CurrentRegistries::new(test_registries().clone()))
        .add_plugins((HurtTimerCountPlugin, PlayerPersistencePlugin))
        .insert_resource(test_item_table())
        .add_plugins((ItemPlugin, InventoryPersistencePlugin))
        .insert_resource(WorldSave(dir.to_owned()));
    app
}

fn spawn_player(app: &mut App) -> Entity {
    let dimension = app
        .world_mut()
        .spawn(ResourceKeyBuf::<Dimension>::from(OVERWORLD))
        .id();
    app.world_mut()
        .spawn((
            Player,
            test_profile(),
            Transform::default(),
            PlayerGameMode::default(),
            PlayerFlying(false),
            PlayerFileState::default(),
            InDimension(dimension),
        ))
        .id()
}

fn s(value: &str) -> Tag {
    Tag::from(value.to_owned())
}

fn doubles(values: [f64; 3]) -> Tag {
    Tag::from(values.map(Tag::Double).to_vec())
}

fn compound_of(entries: Vec<(&str, Tag)>) -> Compound {
    let mut compound = Compound::new();
    for (key, tag) in entries {
        compound.insert(key, tag);
    }
    compound
}

fn compound(entries: Vec<(&str, Tag)>) -> Tag {
    Tag::Compound(compound_of(entries))
}

fn list_of(values: Vec<Tag>) -> Tag {
    Tag::from(values)
}

fn flags(keys: &[&'static str], value: i8) -> Vec<(&'static str, Tag)> {
    keys.iter().map(|key| (*key, Tag::Byte(value))).collect()
}

fn ints(values: &[i32]) -> Tag {
    Tag::from(values.to_vec())
}

fn entity(id: &str) -> Tag {
    compound(vec![
        ("id", s(id)),
        ("Pos", doubles([1.0, 2.0, 3.0])),
        ("UUID", ints(&[7, 8, 9, 10])),
    ])
}

fn entity_entries() -> Vec<(&'static str, Tag)> {
    let uuid = Tag::from(vec![0, 0, 0, UUID as i32]);
    vec![
        ("Pos", doubles([1.5, 64.0, -2.5])),
        ("Motion", doubles([0.125, 0.0, -0.25])),
        (
            "Rotation",
            list_of(vec![Tag::Float(90.0), Tag::Float(-12.5)]),
        ),
        ("fall_distance", Tag::Double(2.5)),
        ("Fire", Tag::Short(-20)),
        ("Air", Tag::Short(299)),
        ("OnGround", Tag::Byte(1)),
        ("Invulnerable", Tag::Byte(0)),
        ("PortalCooldown", Tag::Int(5)),
        ("invulnerable_time", Tag::Int(10)),
        ("UUID", uuid),
        ("CustomName", s("Steve")),
        ("CustomNameVisible", Tag::Byte(1)),
        ("Silent", Tag::Byte(1)),
        ("NoGravity", Tag::Byte(1)),
        ("Glowing", Tag::Byte(1)),
        ("TicksFrozen", Tag::Int(3)),
        ("HasVisualFire", Tag::Byte(1)),
        ("Tags", list_of(vec![s("a"), s("b")])),
        (
            "data",
            compound(vec![("foo", Tag::Int(1)), ("bar", ints(&[1, 2]))]),
        ),
        ("Passengers", list_of(vec![entity("minecraft:pig")])),
    ]
}

fn living_entries() -> Vec<(&'static str, Tag)> {
    vec![
        ("Health", Tag::Float(17.5)),
        ("HurtTime", Tag::Short(2)),
        ("DeathTime", Tag::Short(0)),
        ("AbsorptionAmount", Tag::Float(4.0)),
        (
            "attributes",
            list_of(vec![
                compound(vec![
                    ("id", s("minecraft:max_health")),
                    ("base", Tag::Double(20.0)),
                    (
                        "modifiers",
                        list_of(vec![compound(vec![
                            ("id", s("example:boost")),
                            ("amount", Tag::Double(0.5)),
                            ("operation", s("add_multiplied_base")),
                        ])]),
                    ),
                ]),
                compound(vec![
                    ("id", s("minecraft:scale")),
                    ("base", Tag::Double(2.0)),
                ]),
            ]),
        ),
        (
            "active_effects",
            list_of(vec![compound(vec![
                ("id", s("minecraft:speed")),
                ("amplifier", Tag::Byte(1)),
                ("duration", Tag::Int(600)),
                ("ambient", Tag::Byte(0)),
                ("show_particles", Tag::Byte(1)),
                ("show_icon", Tag::Byte(0)),
                (
                    "hidden_effect",
                    compound(vec![
                        ("amplifier", Tag::Byte(0)),
                        ("duration", Tag::Int(10)),
                        ("ambient", Tag::Byte(0)),
                        ("show_particles", Tag::Byte(1)),
                    ]),
                ),
            ])]),
        ),
        ("FallFlying", Tag::Byte(0)),
        ("sleeping_pos", ints(&[1, 2, 3])),
        ("Brain", compound(vec![("memories", compound(vec![]))])),
        ("last_hurt_by_player", ints(&[1, 2, 3, 4])),
        ("last_hurt_by_player_memory_time", Tag::Int(7)),
        ("last_hurt_by_mob", ints(&[5, 6, 7, 8])),
        ("ticks_since_last_hurt_by_mob", Tag::Int(9)),
        (
            "equipment",
            compound(vec![
                ("offhand", Tag::Compound(saved("shield", 1))),
                (
                    "chest",
                    compound(vec![
                        ("id", s("minecraft:leather_chestplate")),
                        ("count", Tag::Int(1)),
                        (
                            "components",
                            compound(vec![("minecraft:damage", Tag::Int(5))]),
                        ),
                    ]),
                ),
            ]),
        ),
        (
            "locator_bar_icon",
            compound(vec![
                ("style", s("minecraft:default")),
                ("color", Tag::Int(0x00ff_0000)),
            ]),
        ),
        ("current_explosion_impact_pos", doubles([4.0, 5.0, 6.0])),
        ("current_impulse_context_reset_grace_time", Tag::Int(4)),
    ]
}

fn player_entries() -> Vec<(&'static str, Tag)> {
    vec![
        ("Dimension", s("minecraft:overworld")),
        ("playerGameType", Tag::Int(0)),
        ("previousPlayerGameType", Tag::Int(1)),
        (
            "abilities",
            compound(vec![
                ("invulnerable", Tag::Byte(0)),
                ("flying", Tag::Byte(0)),
                ("mayfly", Tag::Byte(0)),
                ("instabuild", Tag::Byte(0)),
                ("mayBuild", Tag::Byte(1)),
                ("flySpeed", Tag::Float(0.05)),
                ("walkSpeed", Tag::Float(0.1)),
            ]),
        ),
        ("foodLevel", Tag::Int(18)),
        ("foodTickTimer", Tag::Int(3)),
        ("foodSaturationLevel", Tag::Float(4.5)),
        ("foodExhaustionLevel", Tag::Float(0.25)),
        ("XpLevel", Tag::Int(7)),
        ("XpTotal", Tag::Int(100)),
        ("Score", Tag::Int(12)),
        ("XpP", Tag::Float(0.5)),
        ("XpSeed", Tag::Int(123_456)),
        (
            "Inventory",
            list_of(vec![
                Tag::Compound(slotted(0, "diamond_sword", 1)),
                Tag::Compound(slotted(9, "cobblestone", 64)),
                Tag::Compound(slotted(35, "cobblestone", 2)),
            ]),
        ),
        ("SelectedItemSlot", Tag::Int(0)),
        (
            "EnderItems",
            list_of(vec![compound(vec![
                ("Slot", Tag::Byte(2)),
                ("id", s("minecraft:diamond_sword")),
                ("count", Tag::Int(1)),
                (
                    "components",
                    compound(vec![(
                        "minecraft:enchantments",
                        compound(vec![("minecraft:sharpness", Tag::Int(3))]),
                    )]),
                ),
            ])]),
        ),
        ("SleepTimer", Tag::Short(0)),
    ]
}

fn world_entries() -> Vec<(&'static str, Tag)> {
    let mut recipe_book = vec![
        ("recipes", list_of(vec![s("minecraft:stick")])),
        ("toBeDisplayed", list_of(vec![s("minecraft:stick")])),
    ];
    recipe_book.extend(flags(
        &[
            "isGuiOpen",
            "isFilteringCraftable",
            "isFurnaceGuiOpen",
            "isFurnaceFilteringCraftable",
            "isBlastingFurnaceGuiOpen",
            "isBlastingFurnaceFilteringCraftable",
            "isSmokerGuiOpen",
            "isSmokerFilteringCraftable",
        ],
        1,
    ));
    vec![
        (
            "LastDeathLocation",
            compound(vec![
                ("dimension", s("minecraft:the_nether")),
                ("pos", ints(&[10, 20, 30])),
            ]),
        ),
        (
            "respawn",
            compound(vec![
                ("dimension", s("minecraft:overworld")),
                ("pos", ints(&[0, 70, 0])),
                ("yaw", Tag::Float(45.0)),
                ("pitch", Tag::Float(-10.0)),
                ("forced", Tag::Byte(1)),
            ]),
        ),
        ("seenCredits", Tag::Byte(1)),
        ("spawn_extra_particles_on_fall", Tag::Byte(0)),
        ("raid_omen_position", ints(&[3, 4, 5])),
        ("entered_nether_pos", doubles([7.0, 8.0, 9.0])),
        ("last_explosion_impact_pos", doubles([1.0, 1.5, 2.0])),
        (
            "warden_spawn_tracker",
            compound(vec![
                ("ticks_since_last_warning", Tag::Int(1)),
                ("warning_level", Tag::Int(2)),
                ("cooldown_ticks", Tag::Int(3)),
            ]),
        ),
        ("recipeBook", compound(recipe_book)),
        ("post_effects", list_of(vec![s("minecraft:nausea")])),
        ("ShoulderEntityLeft", entity("minecraft:parrot")),
        ("ShoulderEntityRight", entity("minecraft:parrot")),
        (
            "RootVehicle",
            compound(vec![
                ("Attach", ints(&[11, 12, 13, 14])),
                ("Entity", entity("minecraft:boat")),
            ]),
        ),
        (
            "ender_pearls",
            list_of(vec![compound(vec![
                ("id", s("minecraft:ender_pearl")),
                ("ender_pearl_dimension", s("minecraft:overworld")),
                ("Pos", doubles([0.0, 1.0, 2.0])),
            ])]),
        ),
    ]
}

fn vanilla_player() -> Compound {
    compound_of(
        [
            entity_entries(),
            living_entries(),
            player_entries(),
            world_entries(),
        ]
        .concat(),
    )
}

fn write_file(dir: &std::path::Path, root: Compound) {
    write_player_dat(
        dir,
        test_profile().id,
        &PlayerDat::new(VERSION.world_version, root),
    )
    .unwrap();
}

#[test]
fn the_player_file_round_trips_and_refuses_keys_outside_the_layout() {
    a_player_file_with_every_key_writes_back_as_the_same_compound();
    a_key_that_the_layout_does_not_list_fails_the_load();
    a_file_without_state_keys_loads_the_defaults_of_the_layout();
    a_key_that_the_game_reads_and_never_writes_is_not_written_back();
    an_unknown_key_inside_a_nested_form_fails_the_load_naming_the_key();
}

fn save(app: &mut App, dir: &std::path::Path, player: Entity) {
    let dat = save_player(app.world_mut(), player, CaptureCause::Autosave).unwrap();
    write_player_dat(dir, test_profile().id, &dat).unwrap();
}

fn a_player_file_with_every_key_writes_back_as_the_same_compound() {
    let dir = temp_world_dir().unwrap();
    let written = vanilla_player();
    write_file(&dir, written.clone());

    let mut app = app(&dir);
    let player = spawn_player(&mut app);
    load_player_file(app.world_mut(), player, &dir, test_profile().id);
    let world = app.world();
    assert!(world.get::<UnreadablePlayerDat>(player).is_none());
    assert_eq!(world.get::<CarriedFileState>(player).unwrap().score, 12);
    assert_eq!(world.get::<Selected>(player), Some(&Selected(0)));
    assert_eq!(world.get::<Slots>(player).unwrap().occupied().count(), 5);
    assert_eq!(world.get::<EnderItems>(player).unwrap().0.len(), 1);

    save(&mut app, &dir, player);
    let rewritten = read_player_dat(&dir, test_profile().id).unwrap().unwrap();

    assert_eq!(
        sorted(Tag::Compound(rewritten.root)),
        sorted(Tag::Compound(written))
    );
    let _ = std::fs::remove_dir_all(dir);
}

fn a_key_that_the_layout_does_not_list_fails_the_load() {
    let dir = temp_world_dir().unwrap();
    let mut root = vanilla_player();
    root.insert("Surprise", "x".to_owned());
    write_file(&dir, root);

    let mut app = app(&dir);
    let player = spawn_player(&mut app);
    load_player_file(app.world_mut(), player, &dir, test_profile().id);

    assert!(app.world().get::<UnreadablePlayerDat>(player).is_some());
    let _ = std::fs::remove_dir_all(dir);
}

fn a_file_without_state_keys_loads_the_defaults_of_the_layout() {
    let dir = temp_world_dir().unwrap();
    let mut root = Compound::new();
    root.insert("Dimension", "minecraft:overworld".to_owned());
    write_file(&dir, root);

    let mut app = app(&dir);
    let player = spawn_player(&mut app);
    let arrival = *app.world().get::<Transform>(player).unwrap();
    load_player_file(app.world_mut(), player, &dir, test_profile().id);

    let world = app.world();
    assert!(world.get::<UnreadablePlayerDat>(player).is_none());
    assert_eq!(world.get::<Transform>(player), Some(&arrival));
    assert_eq!(
        world.get::<PlayerFood>(player),
        Some(&PlayerFood::default())
    );
    assert_eq!(world.get::<Air>(player), Some(&Air::new(300)));
    let _ = std::fs::remove_dir_all(dir);
}

fn a_key_that_the_game_reads_and_never_writes_is_not_written_back() {
    let dir = temp_world_dir().unwrap();
    let mut root = vanilla_player();
    root.insert("Team", "red".to_owned());
    write_file(&dir, root);

    let mut app = app(&dir);
    let player = spawn_player(&mut app);
    load_player_file(app.world_mut(), player, &dir, test_profile().id);
    assert_eq!(
        app.world()
            .get::<CarriedFileState>(player)
            .unwrap()
            .team
            .as_deref(),
        Some("red")
    );
    save(&mut app, &dir, player);

    let rewritten = read_player_dat(&dir, test_profile().id).unwrap().unwrap();
    assert!(rewritten.get("Team").is_none());
    let _ = std::fs::remove_dir_all(dir);
}

fn put_in(tag: &mut Tag, path: &[&str], key: &str, value: Tag) -> Option<()> {
    match (tag, path.split_first()) {
        (Tag::Compound(compound), None) => {
            compound.insert(key, value);
            Some(())
        }
        (Tag::Compound(compound), Some((head, rest))) => {
            let child = compound.get_mut(head)?;
            put_in(child, rest, key, value)
        }
        (Tag::List(items), Some((&"0", rest))) => {
            put_in(items.items_mut().first_mut()?, rest, key, value)
        }
        _ => None,
    }
}

fn an_unknown_key_inside_a_nested_form_fails_the_load_naming_the_key() {
    let nested: [&[&str]; 12] = [
        &["abilities"],
        &["attributes", "0"],
        &["attributes", "0", "modifiers", "0"],
        &["active_effects", "0"],
        &["active_effects", "0", "hidden_effect"],
        &["locator_bar_icon"],
        &["respawn"],
        &["LastDeathLocation"],
        &["warden_spawn_tracker"],
        &["recipeBook"],
        &["RootVehicle"],
        &["Brain"],
    ];
    for path in nested {
        let dir = temp_world_dir().unwrap();
        let mut tag = Tag::Compound(vanilla_player());
        assert!(put_in(&mut tag, path, "Surprise", Tag::Byte(1)).is_some());
        let Tag::Compound(root) = tag else {
            return;
        };
        write_file(&dir, root);

        let mut app = app(&dir);
        let player = spawn_player(&mut app);
        let dat = read_player_dat(&dir, test_profile().id).unwrap().unwrap();
        let registry = app
            .world_mut()
            .remove_resource::<PersistedRegistry>()
            .unwrap();
        let snapshot =
            PersistedSnapshot::from_dat(dat, &registry, std::path::Path::new("x.dat")).unwrap();
        let message = registry
            .apply(app.world_mut(), player, &snapshot)
            .unwrap_err()
            .to_string();
        assert!(message.contains("Surprise"), "{path:?}: {message}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
