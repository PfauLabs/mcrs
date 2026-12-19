use mcrs_minecraft_block_entity::{
    GeneratedBlockEntity, JigsawFront, TrialSpawnerPhase, apply_load_defaults, client_data,
    command_block_edit_data, has_update_packet,
};
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};

fn saved(tags: &[(&str, NbtTag)]) -> NbtCompound {
    let mut compound = NbtCompound::new();
    compound.put_string("id", "minecraft:test".to_owned());
    for name in ["x", "y", "z"] {
        compound.put_int(name, 1);
    }
    for (name, tag) in tags {
        compound.put(name, tag.clone());
    }
    compound
}

fn sorted(mut compound: NbtCompound) -> Vec<(String, NbtTag)> {
    compound.child_tags.sort_by(|a, b| a.0.cmp(&b.0));
    compound.child_tags
}

fn expected(tags: &[(&str, NbtTag)]) -> Vec<(String, NbtTag)> {
    let mut compound = NbtCompound::new();
    for (name, tag) in tags {
        compound.put(name, tag.clone());
    }
    sorted(compound)
}

fn text(value: &str) -> NbtTag {
    NbtTag::String(value.into())
}

fn byte(value: i8) -> NbtTag {
    NbtTag::Byte(value)
}

fn empty_compound() -> NbtTag {
    NbtTag::Compound(NbtCompound::new())
}

fn blank_sign_text() -> NbtTag {
    let mut side = NbtCompound::new();
    side.put_byte("has_glowing_text", 0);
    side.put_string("color", "black".to_owned());
    side.put_list("messages", vec![text(""); 4]);
    NbtTag::Compound(side)
}

fn air_state() -> NbtCompound {
    let mut state = NbtCompound::new();
    state.put_string("Name", "minecraft:air".to_owned());
    state
}

fn structure_block(overrides: &[(&str, NbtTag)]) -> Vec<(String, NbtTag)> {
    let mut tags = vec![
        ("name", text("")),
        ("author", text("")),
        ("metadata", text("")),
        ("posX", NbtTag::Int(0)),
        ("posY", NbtTag::Int(1)),
        ("posZ", NbtTag::Int(0)),
        ("sizeX", NbtTag::Int(0)),
        ("sizeY", NbtTag::Int(0)),
        ("sizeZ", NbtTag::Int(0)),
        ("rotation", text("NONE")),
        ("mirror", text("NONE")),
        ("mode", text("DATA")),
        ("ignoreEntities", byte(1)),
        ("strict", byte(0)),
        ("powered", byte(0)),
        ("showair", byte(0)),
        ("showboundingbox", byte(1)),
        ("integrity", NbtTag::Float(1.0)),
        ("seed", NbtTag::Long(0)),
    ];
    for (name, tag) in overrides {
        if let Some(slot) = tags.iter_mut().find(|(known, _)| known == name) {
            slot.1 = tag.clone();
        }
    }
    expected(&tags)
}

fn jigsaw(name: &str, joint: &str) -> Vec<(String, NbtTag)> {
    expected(&[
        ("name", text(name)),
        ("target", text("minecraft:empty")),
        ("pool", text("minecraft:empty")),
        ("final_state", text("minecraft:air")),
        ("joint", text(joint)),
        ("placement_priority", NbtTag::Int(0)),
        ("selection_priority", NbtTag::Int(0)),
    ])
}

struct Case {
    name: &'static str,
    kind: BlockEntityType,
    front: JigsawFront,
    phase: TrialSpawnerPhase,
    input: NbtCompound,
    want: Vec<(String, NbtTag)>,
}

fn case(
    name: &'static str,
    kind: BlockEntityType,
    input: NbtCompound,
    want: Vec<(String, NbtTag)>,
) -> Case {
    Case {
        name,
        kind,
        front: JigsawFront::default(),
        phase: TrialSpawnerPhase::default(),
        input,
        want,
    }
}

fn check(cases: Vec<Case>) {
    for mut case in cases {
        apply_load_defaults(case.kind, &mut case.input, case.front);
        let sent = sorted(client_data(case.kind, case.input, case.phase));
        assert_eq!(sent, case.want, "{}", case.name);
    }
}

#[test]
fn a_spawner_sends_its_timers_and_the_trial_spawner_its_next_spawn_time() {
    use BlockEntityType::*;
    let spawn_data = NbtTag::Compound(saved(&[]));
    let mut active = case(
        "trial spawner drops the configs and keeps the next spawn time of an active block",
        TrialSpawner,
        saved(&[
            ("normal_config", text("minecraft:trial_chamber/basic")),
            ("ominous_config", text("minecraft:trial_chamber/ominous")),
            ("target_cooldown_length", NbtTag::Int(36000)),
            ("cooldown_ends_at", NbtTag::Long(9)),
            ("spawn_data", spawn_data.clone()),
        ]),
        expected(&[
            ("spawn_data", spawn_data),
            ("next_mob_spawns_at", NbtTag::Long(0)),
        ]),
    );
    active.phase = TrialSpawnerPhase::Active;
    check(vec![
        active,
        case(
            "trial spawner in another state sends no next spawn time",
            TrialSpawner,
            saved(&[("next_mob_spawns_at", NbtTag::Long(77))]),
            expected(&[]),
        ),
        case(
            "a spawner keeps its timers and not its potentials",
            MobSpawner,
            saved(&[
                ("Delay", NbtTag::Short(20)),
                ("SpawnPotentials", NbtTag::List(Vec::new())),
            ]),
            expected(&[
                ("Delay", NbtTag::Short(20)),
                ("MinSpawnDelay", NbtTag::Short(200)),
                ("MaxSpawnDelay", NbtTag::Short(800)),
                ("SpawnCount", NbtTag::Short(4)),
                ("MaxNearbyEntities", NbtTag::Short(6)),
                ("RequiredPlayerRange", NbtTag::Short(16)),
                ("SpawnRange", NbtTag::Short(4)),
            ]),
        ),
        case(
            "a spawner takes the load default for a wrong type and the short width for a number",
            MobSpawner,
            saved(&[
                ("Delay", text("x")),
                ("SpawnCount", byte(7)),
                ("MinSpawnDelay", NbtTag::Int(300)),
                ("MaxSpawnDelay", NbtTag::Short(900)),
                ("MaxNearbyEntities", NbtTag::Short(6)),
                ("RequiredPlayerRange", NbtTag::Short(16)),
                ("SpawnRange", NbtTag::Short(4)),
            ]),
            expected(&[
                ("Delay", NbtTag::Short(20)),
                ("MinSpawnDelay", NbtTag::Short(300)),
                ("MaxSpawnDelay", NbtTag::Short(900)),
                ("SpawnCount", NbtTag::Short(7)),
                ("MaxNearbyEntities", NbtTag::Short(6)),
                ("RequiredPlayerRange", NbtTag::Short(16)),
                ("SpawnRange", NbtTag::Short(4)),
            ]),
        ),
        case(
            "a spawner rounds a fraction down and limits it to the load width of the key",
            MobSpawner,
            saved(&[
                ("Delay", NbtTag::Double(40000.7)),
                ("MinSpawnDelay", NbtTag::Float(40000.7)),
                ("SpawnRange", NbtTag::Float(-2.5)),
            ]),
            expected(&[
                ("Delay", NbtTag::Short(32767)),
                ("MinSpawnDelay", NbtTag::Short(-25536)),
                ("MaxSpawnDelay", NbtTag::Short(800)),
                ("SpawnCount", NbtTag::Short(4)),
                ("MaxNearbyEntities", NbtTag::Short(6)),
                ("RequiredPlayerRange", NbtTag::Short(16)),
                ("SpawnRange", NbtTag::Short(-3)),
            ]),
        ),
        case(
            "a beacon does not load its levels",
            BlockEntityType::Beacon,
            saved(&[("Levels", NbtTag::Int(3))]),
            expected(&[("Levels", NbtTag::Int(0))]),
        ),
    ]);
}

#[test]
fn a_sign_sends_its_texts_and_the_op_flag_only_when_true() {
    check(vec![
        case(
            "a sign sends allow_op_features only when it is true",
            BlockEntityType::Sign,
            saved(&[("is_waxed", byte(0)), ("allow_op_features", byte(0))]),
            expected(&[
                ("front_text", blank_sign_text()),
                ("back_text", blank_sign_text()),
                ("is_waxed", byte(0)),
            ]),
        ),
        case(
            "a sign keeps a text of the right type and replaces one of the wrong type",
            BlockEntityType::Sign,
            saved(&[
                ("front_text", NbtTag::Compound(saved(&[]))),
                ("back_text", text("oops")),
                ("is_waxed", NbtTag::Int(1)),
            ]),
            expected(&[
                ("front_text", NbtTag::Compound(saved(&[]))),
                ("back_text", blank_sign_text()),
                ("is_waxed", byte(1)),
            ]),
        ),
    ]);
}

#[test]
fn a_structure_block_and_a_jigsaw_repair_what_they_load() {
    use BlockEntityType::*;
    let mut vertical = case(
        "a jigsaw with a vertical front defaults to a rollable joint",
        Jigsaw,
        saved(&[("name", text("minecraft:a")), ("joint", text("bogus"))]),
        jigsaw("minecraft:a", "rollable"),
    );
    vertical.front = JigsawFront::Vertical;
    check(vec![
        case(
            "a structure block converts to an int, rounding a fraction down, before the clamp",
            StructureBlock,
            saved(&[
                ("posX", NbtTag::Long(2_147_483_648)),
                ("posZ", NbtTag::Float(47.9)),
                ("sizeX", NbtTag::Float(-0.5)),
            ]),
            structure_block(&[("posX", NbtTag::Int(-48)), ("posZ", NbtTag::Int(47))]),
        ),
        case(
            "a structure block clamps its offsets and sizes and repairs its names",
            StructureBlock,
            saved(&[
                ("posX", NbtTag::Int(100)),
                ("sizeY", NbtTag::Int(-5)),
                ("sizeZ", NbtTag::Int(60)),
                ("rotation", text("bogus")),
                ("mirror", text("LEFT_RIGHT")),
                ("mode", text("bogus")),
                ("author", NbtTag::Int(1)),
            ]),
            structure_block(&[
                ("posX", NbtTag::Int(48)),
                ("sizeZ", NbtTag::Int(48)),
                ("mirror", text("LEFT_RIGHT")),
            ]),
        ),
        case(
            "a structure block name gets its namespace",
            StructureBlock,
            saved(&[("name", text("foo"))]),
            structure_block(&[("name", text("minecraft:foo"))]),
        ),
        case(
            "a structure block name that is no resource location becomes empty",
            StructureBlock,
            saved(&[("name", text("Not A Name"))]),
            structure_block(&[]),
        ),
        vertical,
        case(
            "a jigsaw with a horizontal front keeps a saved joint",
            Jigsaw,
            saved(&[("joint", text("rollable")), ("pool", NbtTag::Int(1))]),
            jigsaw("minecraft:empty", "rollable"),
        ),
    ]);
}

#[test]
fn the_other_types_send_their_own_keys_and_no_others() {
    use BlockEntityType::*;
    check(vec![
        case(
            "a plain banner sends empty components",
            Banner,
            saved(&[("CustomName", text("flag"))]),
            expected(&[
                ("components", empty_compound()),
                ("CustomName", text("flag")),
            ]),
        ),
        case(
            "an empty campfire sends an empty list and no cooking times",
            Campfire,
            saved(&[("CookingTimes", NbtTag::IntArray(vec![0; 4]))]),
            expected(&[("Items", NbtTag::List(Vec::new()))]),
        ),
        case(
            "a decorated pot keeps no loot table",
            DecoratedPot,
            saved(&[
                ("LootTable", text("minecraft:chests/x")),
                ("LootTableSeed", NbtTag::Long(5)),
                ("sherds", NbtTag::List(vec![text("minecraft:brick")])),
            ]),
            expected(&[("sherds", NbtTag::List(vec![text("minecraft:brick")]))]),
        ),
        case(
            "a brushable block sends a hit direction as a byte",
            BrushableBlock,
            saved(&[("hit_direction", NbtTag::Int(5))]),
            expected(&[("hit_direction", byte(5))]),
        ),
        case(
            "a brushable block with an invalid or absent hit direction sends none",
            BrushableBlock,
            saved(&[
                ("hit_direction", byte(6)),
                ("item", text("minecraft:stick")),
            ]),
            expected(&[("item", text("minecraft:stick"))]),
        ),
        case(
            "a piston without saved values sends its defaults",
            Piston,
            saved(&[]),
            expected(&[
                ("blockState", NbtTag::Compound(air_state())),
                ("facing", byte(0)),
                ("progress", NbtTag::Float(0.0)),
                ("extending", byte(0)),
                ("source", byte(0)),
            ]),
        ),
        case(
            "a chest sends nothing",
            Chest,
            saved(&[("Items", NbtTag::List(Vec::new()))]),
            expected(&[]),
        ),
    ]);
}

#[test]
fn a_typed_value_sends_the_keys_that_its_state_requires() {
    let cases = [
        (
            "an active trial spawner sends a zero next spawn time",
            "minecraft:trial_spawner",
            BlockEntityType::TrialSpawner,
            TrialSpawnerPhase::Active,
            expected(&[("next_mob_spawns_at", NbtTag::Long(0))]),
        ),
        (
            "a plain banner sends empty components",
            "minecraft:banner",
            BlockEntityType::Banner,
            TrialSpawnerPhase::Other,
            expected(&[("components", empty_compound())]),
        ),
    ];
    for (name, id, kind, phase, want) in cases {
        let mut input = saved(&[]);
        input.put_string("id", id.to_owned());
        let typed = GeneratedBlockEntity::from_compound(&input).expect("a bare block entity loads");
        let written = mcrs_minecraft_nbt_serde::to_nbt_compound(&typed).expect("and writes");
        assert_eq!(sorted(client_data(kind, written, phase)), want, "{name}");
    }
}

#[test]
fn a_game_master_gets_the_command_block_values() {
    let cases = [
        (
            "output and execution are kept while tracked",
            saved(&[
                ("Command", text("say hi")),
                ("TrackOutput", byte(1)),
                ("UpdateLastExecution", byte(1)),
                ("LastOutput", text("hi")),
                ("LastExecution", NbtTag::Long(3)),
                ("components", empty_compound()),
            ]),
            expected(&[
                ("Command", text("say hi")),
                ("TrackOutput", byte(1)),
                ("UpdateLastExecution", byte(1)),
                ("LastOutput", text("hi")),
                ("LastExecution", NbtTag::Long(3)),
            ]),
        ),
        (
            "output and execution go when not tracked",
            saved(&[
                ("Command", text("say hi")),
                ("TrackOutput", byte(0)),
                ("UpdateLastExecution", byte(0)),
                ("LastOutput", text("hi")),
                ("LastExecution", NbtTag::Long(3)),
            ]),
            expected(&[
                ("Command", text("say hi")),
                ("TrackOutput", byte(0)),
                ("UpdateLastExecution", byte(0)),
            ]),
        ),
    ];
    for (name, input, want) in cases {
        assert_eq!(sorted(command_block_edit_data(input)), want, "{name}");
    }
}

#[test]
fn the_update_packet_goes_to_a_type_that_the_table_marks() {
    for (kind, want) in [
        (BlockEntityType::Chest, false),
        (BlockEntityType::Sign, true),
    ] {
        assert_eq!(has_update_packet(kind), want, "{kind:?}");
    }
}
