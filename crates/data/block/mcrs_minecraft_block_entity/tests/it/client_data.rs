use mcrs_minecraft_block_entity::{JigsawFront, SavedBlockEntity, TrialSpawnerPhase};
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_registry_fixtures::corpus;
use mcrs_test_alloc::allocations;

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

fn expected(tags: &[(&str, NbtTag)]) -> NbtCompound {
    let mut compound = NbtCompound::new();
    for (name, tag) in tags {
        compound.put(name, tag.clone());
    }
    compound
}

fn text(value: &str) -> NbtTag {
    NbtTag::String(value.into())
}

fn byte(value: i8) -> NbtTag {
    NbtTag::Byte(value)
}

fn blank_sign_text() -> NbtTag {
    let mut side = NbtCompound::new();
    side.put_byte("has_glowing_text", 0);
    side.put_string("color", "black".to_owned());
    side.put_list("messages", vec![text(""); 4]);
    NbtTag::Compound(side)
}

fn jigsaw(name: &str, joint: &str) -> NbtCompound {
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
    want: NbtCompound,
}

fn case(name: &'static str, kind: BlockEntityType, input: NbtCompound, want: NbtCompound) -> Case {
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
        case.input
            .put_string("id", case.kind.as_static_str().to_owned());
        let entry = SavedBlockEntity::read(case.input, |_| case.front).entity;
        let sent = entry
            .modelled()
            .map(|entry| entry.client_data(case.phase, corpus()));
        assert!(
            sent.as_ref()
                .is_some_and(|sent| sent.eq_unordered(&case.want)),
            "{}: {sent:?} != {:?}",
            case.name,
            case.want
        );
    }
}

fn loaded(input: NbtCompound, case: &str) -> SavedBlockEntity {
    let read = SavedBlockEntity::read(input, |_| JigsawFront::default());
    assert!(read.fault.is_none(), "{case}: {:?}", read.fault);
    read.entity
}

#[test]
fn a_spawner_sends_its_timers_and_the_trial_spawner_its_next_spawn_time() {
    use BlockEntityType::*;
    let spawn_data = parse("{entity:{}}").unwrap();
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
            "a sign replaces a text of the wrong type and a side without messages",
            BlockEntityType::Sign,
            saved(&[
                ("front_text", NbtTag::Compound(saved(&[]))),
                ("back_text", text("oops")),
                ("is_waxed", NbtTag::Int(1)),
            ]),
            expected(&[
                ("front_text", blank_sign_text()),
                ("back_text", blank_sign_text()),
                ("is_waxed", byte(1)),
            ]),
        ),
    ]);
}

#[test]
fn a_jigsaw_repairs_what_it_loads() {
    use BlockEntityType::*;
    let mut vertical = case(
        "a jigsaw with a vertical front defaults to a rollable joint",
        Jigsaw,
        saved(&[("name", text("minecraft:a")), ("joint", text("bogus"))]),
        jigsaw("minecraft:a", "rollable"),
    );
    vertical.front = JigsawFront::Vertical;
    check(vec![
        vertical,
        case(
            "a jigsaw with a horizontal front keeps a saved joint",
            Jigsaw,
            saved(&[("joint", text("rollable")), ("pool", NbtTag::Int(1))]),
            jigsaw("minecraft:empty", "rollable"),
        ),
    ]);
}

const OTHER_TYPES: &[(&str, BlockEntityType, &str, &str)] = &[
    (
        "a plain banner sends empty components",
        BlockEntityType::Banner,
        r#"{CustomName:"flag"}"#,
        r#"{components:{},CustomName:"flag"}"#,
    ),
    (
        "an empty campfire sends an empty list and no cooking times",
        BlockEntityType::Campfire,
        "{CookingTimes:[I;0,0,0,0]}",
        "{Items:[]}",
    ),
    (
        "a decorated pot keeps no loot table",
        BlockEntityType::DecoratedPot,
        r#"{LootTable:"minecraft:chests/x",LootTableSeed:5L,sherds:{left:{id:"minecraft:brick"}}}"#,
        r#"{sherds:{left:{id:"minecraft:brick"}}}"#,
    ),
    (
        "a brushable block sends a hit direction as a byte",
        BlockEntityType::BrushableBlock,
        "{hit_direction:5}",
        "{hit_direction:5b}",
    ),
    (
        "a brushable block with an invalid or absent hit direction sends none",
        BlockEntityType::BrushableBlock,
        r#"{hit_direction:6b,item:{id:"minecraft:stick",count:1}}"#,
        r#"{item:{id:"minecraft:stick",count:1}}"#,
    ),
    (
        "a chest sends nothing",
        BlockEntityType::Chest,
        "{Items:[]}",
        "{}",
    ),
    (
        "a dropper sends nothing",
        BlockEntityType::Dropper,
        "{Items:[]}",
        "{}",
    ),
    (
        "a shulker box sends nothing",
        BlockEntityType::ShulkerBox,
        "{}",
        "{}",
    ),
    (
        "a crafter sends nothing",
        BlockEntityType::Crafter,
        "{}",
        "{}",
    ),
    (
        "a command block sends nothing in its chunk entry",
        BlockEntityType::CommandBlock,
        r#"{Command:"say hi"}"#,
        "{}",
    ),
    (
        "a hanging sign sends what a sign sends",
        BlockEntityType::HangingSign,
        "{}",
        "{front_text:BLANK,back_text:BLANK,is_waxed:0b}",
    ),
    (
        "a beacon sends no layers before its first count and no lock",
        BlockEntityType::Beacon,
        "{Levels:3,lock:{}}",
        "{Levels:0}",
    ),
    (
        "a piston sends its block and its motion",
        BlockEntityType::Piston,
        r#"{blockState:"minecraft:stone",facing:1b}"#,
        r#"{blockState:"minecraft:stone",facing:1b,progress:0.0f,extending:0b,source:0b}"#,
    ),
    (
        "a piston block state without a namespace gets one",
        BlockEntityType::Piston,
        r#"{blockState:"stone"}"#,
        r#"{blockState:"minecraft:stone",facing:0b,progress:0.0f,extending:0b,source:0b}"#,
    ),
    (
        "a piston default block state sends its name",
        BlockEntityType::Piston,
        r#"{blockState:"minecraft:oak_stairs"}"#,
        r#"{blockState:"minecraft:oak_stairs",facing:0b,progress:0.0f,extending:0b,source:0b}"#,
    ),
    (
        "a piston block state string with properties is air",
        BlockEntityType::Piston,
        r#"{blockState:"minecraft:oak_stairs[facing=east]"}"#,
        r#"{blockState:"minecraft:air",facing:0b,progress:0.0f,extending:0b,source:0b}"#,
    ),
    (
        "a piston block state with a bad name is air",
        BlockEntityType::Piston,
        r#"{blockState:"Nope"}"#,
        r#"{blockState:"minecraft:air",facing:0b,progress:0.0f,extending:0b,source:0b}"#,
    ),
    (
        "a piston block state compound drops an invalid value and an unknown property",
        BlockEntityType::Piston,
        r#"{blockState:{id:"minecraft:oak_stairs",properties:{facing:"up",half:"top",secret:"x"}}}"#,
        r#"{blockState:{id:"minecraft:oak_stairs",properties:{facing:"north",half:"top",shape:"straight",waterlogged:"false"}},facing:0b,progress:0.0f,extending:0b,source:0b}"#,
    ),
    (
        "a piston block state with properties of a wrong type has the default ones",
        BlockEntityType::Piston,
        r#"{blockState:{id:"minecraft:oak_stairs",properties:5}}"#,
        r#"{blockState:"minecraft:oak_stairs",facing:0b,progress:0.0f,extending:0b,source:0b}"#,
    ),
    (
        "a piston block state value that is no string is skipped",
        BlockEntityType::Piston,
        r#"{blockState:{id:"minecraft:oak_stairs",properties:{waterlogged:1b}}}"#,
        r#"{blockState:"minecraft:oak_stairs",facing:0b,progress:0.0f,extending:0b,source:0b}"#,
    ),
    (
        "a piston block state of an unknown block is air",
        BlockEntityType::Piston,
        r#"{blockState:{id:"minecraft:nope"}}"#,
        r#"{blockState:"minecraft:air",facing:0b,progress:0.0f,extending:0b,source:0b}"#,
    ),
    (
        "a piston block state compound without an id is air",
        BlockEntityType::Piston,
        r"{blockState:{properties:{}}}",
        r#"{blockState:"minecraft:air",facing:0b,progress:0.0f,extending:0b,source:0b}"#,
    ),
    (
        "a piston block state of a wrong type is air",
        BlockEntityType::Piston,
        r"{blockState:5}",
        r#"{blockState:"minecraft:air",facing:0b,progress:0.0f,extending:0b,source:0b}"#,
    ),
    (
        "a conduit sends its target",
        BlockEntityType::Conduit,
        "{Target:[I;1,2,3,4]}",
        "{Target:[I;1,2,3,4]}",
    ),
    (
        "a structure block sends the clamped values and the defaults",
        BlockEntityType::StructureBlock,
        r#"{sizeX:100,mode:"LOAD"}"#,
        r#"{name:"",author:"",metadata:"",posX:0,posY:1,posZ:0,sizeX:48,sizeY:0,sizeZ:0,rotation:"NONE",mirror:"NONE",mode:"LOAD",ignoreEntities:1b,strict:0b,powered:0b,showair:0b,showboundingbox:1b,integrity:1.0f,seed:0L}"#,
    ),
    (
        "a shelf sends its items and its alignment",
        BlockEntityType::Shelf,
        "{}",
        "{Items:[],align_items_to_bottom:0b}",
    ),
    (
        "a test block sends its mode",
        BlockEntityType::TestBlock,
        "{}",
        r#"{mode:"fail",message:"",powered:0b}"#,
    ),
    (
        "a test instance block sends the default data",
        BlockEntityType::TestInstanceBlock,
        "{}",
        r#"{data:{size:[I;0,0,0],ignore_entities:0b,rotation:"none",status:"cleared"}}"#,
    ),
];

#[test]
fn the_other_types_send_their_own_keys_and_no_others() {
    let cases = OTHER_TYPES.iter().map(|&(name, kind, input, want)| {
        let compound = |text: &str| match parse(&filled(text)) {
            Some(NbtTag::Compound(compound)) => compound,
            _ => panic!("{name}"),
        };
        let mut input = compound(input);
        for axis in ["x", "y", "z"] {
            input.put_int(axis, 1);
        }
        case(name, kind, input, compound(want))
    });
    check(cases.collect());
}

#[test]
fn a_full_chest_costs_the_chunk_packet_no_allocation() {
    let mut item = NbtCompound::new();
    item.put_string("id", "minecraft:bread".to_owned());
    let mut chest = saved(&[("Items", NbtTag::List(vec![NbtTag::Compound(item); 27]))]);
    chest.put_string("id", "minecraft:chest".to_owned());
    let entry = loaded(chest, "a full chest");
    let entry = entry.modelled().expect("a full chest");
    let blocks = corpus();
    let before = allocations();
    let sent = entry.client_data(TrialSpawnerPhase::Other, blocks);
    assert_eq!(allocations() - before, 0);
    assert_eq!(sent, NbtCompound::new());
}

fn parse(text: &str) -> Option<NbtTag> {
    mcrs_minecraft_snbt::parse_tag(text).ok()
}

const TEXT: &str = r#"{text:"t",bold:1b,secret:"x"}"#;
const KNOWN_TEXT: &str = r#"{text:"t",bold:1b}"#;
const STACK: &str = r#"id:"minecraft:apple",count:1,secret:"x",components:{"minecraft:custom_data":{secret:"x"},"minecraft:custom_name":TEXT,"minecraft:food":{nutrition:1,saturation:1.0f,secret:"x"},"mcrs:secret":{a:1}}"#;
const KNOWN_STACK: &str = r#"id:"minecraft:apple",count:1,components:{"minecraft:custom_data":{secret:"x"},"minecraft:custom_name":KNOWN_TEXT,"minecraft:food":{nutrition:1,saturation:1.0f}}"#;
const SPAWN: &str = r#"{secret:"x",entity:{id:"minecraft:zombie",secret:"x",raw:[B;1b]},custom_spawn_rules:{block_light_limit:{min_inclusive:0,max_inclusive:5,secret:"x"},secret:"x"},equipment:{loot_table:"minecraft:empty",slot_drop_chances:{head:0.5f,secret:1.0f},secret:"x"}}"#;
const KNOWN_SPAWN: &str = r#"{entity:{id:"minecraft:zombie",secret:"x",raw:[B;1b]},custom_spawn_rules:{block_light_limit:[0,5]},equipment:{loot_table:"minecraft:empty",slot_drop_chances:{head:0.5f}}}"#;
const BLANK: &str = r#"{has_glowing_text:0b,color:"black",messages:["","","",""]}"#;
const SPAWNER: &str = "Delay:20s,MinSpawnDelay:200s,MaxSpawnDelay:800s,SpawnCount:4s,MaxNearbyEntities:6s,RequiredPlayerRange:16s,SpawnRange:4s";

fn nested_hovers(levels: usize, leaf: &str) -> String {
    (0..levels).fold(leaf.to_owned(), |text, _| {
        format!(
            r#"{{text:"x",hover_event:{{action:"show_item",id:"minecraft:apple",components:{{"minecraft:custom_name":{text}}}}}}}"#
        )
    })
}

fn filled(template: &str) -> String {
    template
        .replace("HOVERS16", &nested_hovers(16, r#""a""#))
        .replace("HOVERS17", &nested_hovers(17, r#""a""#))
        .replace("TRIMMED16", &nested_hovers(16, r#""x""#))
        .replace("KNOWN_STACK", KNOWN_STACK)
        .replace("STACK", STACK)
        .replace("KNOWN_SPAWN", KNOWN_SPAWN)
        .replace("SPAWNER", SPAWNER)
        .replace("SPAWN}", &format!("{SPAWN}}}"))
        .replace("SPAWN,", &format!("{SPAWN},"))
        .replace("KNOWN_TEXT", KNOWN_TEXT)
        .replace("TEXT", TEXT)
        .replace("BLANK", BLANK)
}

const UNKNOWN_KEYS: &[(&str, &str, &str)] = &[
    (
        "sign",
        r#"{id:"minecraft:sign",secret:"x",is_waxed:1b,back_text:BLANK,front_text:{secret:"x",has_glowing_text:0b,color:"black",messages:[TEXT,{translate:"b",with:[TEXT],secret:"x"},{text:"c",extra:[TEXT],secret:"x"},{text:"d",click_event:{action:"custom",id:"a:b",payload:{secret:"x"},secret:"x"},hover_event:{action:"show_text",value:TEXT,secret:"x"}}]}}"#,
        r#"{is_waxed:1b,back_text:BLANK,front_text:{has_glowing_text:0b,color:"black",messages:[KNOWN_TEXT,{translate:"b",with:[KNOWN_TEXT]},{text:"c",extra:[KNOWN_TEXT]},{text:"d",click_event:{action:"custom",id:"a:b",payload:{secret:"x"}},hover_event:{action:"show_text",value:KNOWN_TEXT}}]}}"#,
    ),
    (
        "inline dialog",
        r#"{id:"minecraft:skull",custom_name:{text:"t",click_event:{action:"show_dialog",dialog:{type:"minecraft:multi_action",secret:"x",title:TEXT,body:{type:"minecraft:plain_message",contents:TEXT,secret:"x"},actions:[{label:"a",secret:"x",action:{type:"minecraft:dynamic/custom",id:"a:b",additions:{secret:"x"},secret:"x"}},{label:"d",action:{type:"minecraft:show_dialog",dialog:{type:"minecraft:notice",title:"n",secret:"x"}}}]}}}}"#,
        r#"{custom_name:{text:"t",click_event:{action:"show_dialog",dialog:{type:"minecraft:multi_action",title:KNOWN_TEXT,body:{type:"minecraft:plain_message",contents:KNOWN_TEXT},actions:[{label:"a",action:{type:"minecraft:dynamic/custom",id:"a:b",additions:{secret:"x"}}},{label:"d",action:{type:"minecraft:show_dialog",dialog:{type:"minecraft:notice",title:"n"}}}]}}}}"#,
    ),
    (
        "dialog in a name of a stack and in a hover in it",
        r#"{id:"minecraft:campfire",Items:[{Slot:0b,id:"minecraft:apple",count:1,components:{"minecraft:custom_name":{text:"t",click_event:{action:"show_dialog",dialog:{type:"minecraft:notice",title:"n",secret:"x"}}},"minecraft:lore":[{text:"h",hover_event:{action:"show_item",id:"minecraft:apple",components:{"minecraft:item_name":{text:"a",click_event:{action:"show_dialog",dialog:{type:"minecraft:notice",title:"m",secret:"x"}}}}}}]}}]}"#,
        r#"{Items:[{Slot:0b,id:"minecraft:apple",count:1,components:{"minecraft:custom_name":{text:"t",click_event:{action:"show_dialog",dialog:{type:"minecraft:notice",title:"n"}}},"minecraft:lore":[{text:"h",hover_event:{action:"show_item",id:"minecraft:apple",components:{"minecraft:item_name":{text:"a",click_event:{action:"show_dialog",dialog:{type:"minecraft:notice",title:"m"}}}}}}]}}]}"#,
    ),
    (
        "item of a hover",
        r#"{id:"minecraft:skull",custom_name:{text:"h",hover_event:{action:"show_item",id:"minecraft:apple",secret:"x",components:{"minecraft:custom_data":{a:1},"mcrs:secret":{}}}}}"#,
        r#"{custom_name:{text:"h",hover_event:{action:"show_item",id:"minecraft:apple",components:{"minecraft:custom_data":{a:1}}}}}"#,
    ),
    (
        "spawner",
        r#"{id:"minecraft:mob_spawner",secret:"x",SpawnData:SPAWN}"#,
        r"{SPAWNER,SpawnData:KNOWN_SPAWN}",
    ),
    (
        "trial spawner",
        r#"{id:"minecraft:trial_spawner",secret:"x",spawn_data:SPAWN}"#,
        r"{spawn_data:KNOWN_SPAWN}",
    ),
    (
        "skull",
        r#"{id:"minecraft:skull",secret:"x",custom_name:TEXT,profile:{name:"Nobody",id:[I;1,2,3,4],properties:[{name:"textures",value:"e30=",secret:"x"}],secret:"x"}}"#,
        r#"{custom_name:KNOWN_TEXT,profile:{name:"Nobody",id:[I;1,2,3,4],properties:[{name:"textures",value:"e30="}]}}"#,
    ),
    (
        "banner",
        r#"{id:"minecraft:banner",secret:"x",CustomName:TEXT,patterns:[{pattern:"minecraft:stripe_top",color:"blue",secret:"x"}],components:{"minecraft:custom_data":{secret:"x"},"minecraft:item_name":TEXT,"mcrs:secret":{a:1},"!minecraft:lore":{}}}"#,
        r#"{CustomName:KNOWN_TEXT,patterns:[{pattern:"minecraft:stripe_top",color:"blue"}],components:{"minecraft:custom_data":{secret:"x"},"minecraft:item_name":KNOWN_TEXT}}"#,
    ),
    (
        "campfire",
        r#"{id:"minecraft:campfire",secret:"x",Items:[{Slot:0b,STACK}]}"#,
        r"{Items:[{Slot:0b,KNOWN_STACK}]}",
    ),
    (
        "brushable block",
        r#"{id:"minecraft:brushable_block",secret:"x",item:{Slot:0b,STACK}}"#,
        r"{item:{KNOWN_STACK}}",
    ),
    (
        "decorated pot",
        r#"{id:"minecraft:decorated_pot",secret:"x",item:{STACK},sherds:{secret:"x",left:{id:"minecraft:angler_pottery_sherd",secret:"x"}}}"#,
        r#"{item:{KNOWN_STACK},sherds:{left:{id:"minecraft:angler_pottery_sherd"}}}"#,
    ),
    (
        "vault",
        r#"{id:"minecraft:vault",secret:"x",shared_data:{secret:"x",connected_particles_range:5.0d,display_item:{id:"minecraft:apple",count:1,secret:"x",components:{"minecraft:custom_data":{secret:"x"}}}}}"#,
        r#"{shared_data:{connected_particles_range:5.0d,display_item:{id:"minecraft:apple",count:1,components:{"minecraft:custom_data":{secret:"x"}}}}}"#,
    ),
    (
        "chest",
        r#"{id:"minecraft:chest",secret:"x",Items:[{Slot:0b,STACK}],components:{"minecraft:custom_data":{secret:"x"}}}"#,
        "{}",
    ),
    (
        "invalid style field of a name",
        r#"{id:"minecraft:skull",custom_name:{text:"t",bold:1b,color:"secret"}}"#,
        r"{custom_name:KNOWN_TEXT}",
    ),
    (
        "invalid component of a stack",
        r#"{id:"minecraft:brushable_block",item:{id:"minecraft:apple",count:1,components:{"minecraft:custom_name":"t","minecraft:max_stack_size":"secret"}}}"#,
        r#"{item:{id:"minecraft:apple",count:1,components:{"minecraft:custom_name":"t"}}}"#,
    ),
    (
        "invalid sound, profile id and name",
        r#"{id:"minecraft:skull",note_block_sound:"A B",profile:{name:"Nobody",id:"x",secret:"x"},custom_name:{secret:"x"}}"#,
        "{}",
    ),
    (
        "invalid profile",
        r#"{id:"minecraft:skull",profile:[{secret:"x"}]}"#,
        "{}",
    ),
    (
        "invalid pattern",
        r#"{id:"minecraft:banner",patterns:[{pattern:"minecraft:stripe_top",color:"secret"},{pattern:"minecraft:stripe_top",color:"blue"}]}"#,
        r#"{components:{},patterns:[{pattern:"minecraft:stripe_top",color:"blue"}]}"#,
    ),
    (
        "invalid item of a list",
        r#"{id:"minecraft:campfire",Items:[{Slot:0b,id:"mcrs:secret",count:1},{Slot:1b,id:"minecraft:apple",count:1}]}"#,
        r#"{Items:[{Slot:1b,id:"minecraft:apple",count:1}]}"#,
    ),
    (
        "invalid item",
        r#"{id:"minecraft:decorated_pot",item:{id:"mcrs:secret",count:1},sherds:{left:{id:"mcrs:secret"},right:"minecraft:brick"}}"#,
        r#"{sherds:{right:{id:"minecraft:brick"}}}"#,
    ),
    (
        "unknown component of the display item",
        r#"{id:"minecraft:vault",shared_data:{display_item:{STACK}}}"#,
        r"{shared_data:{}}",
    ),
    (
        "invalid spawn data",
        r#"{id:"minecraft:mob_spawner",SpawnData:{secret:"x"}}"#,
        r"{SPAWNER}",
    ),
    (
        "invalid spawn rules",
        r#"{id:"minecraft:mob_spawner",SpawnData:{entity:{id:"minecraft:zombie"},custom_spawn_rules:{block_light_limit:{secret:"x"}},equipment:{secret:"x"}}}"#,
        r#"{SPAWNER,SpawnData:{entity:{id:"minecraft:zombie"},custom_spawn_rules:{}}}"#,
    ),
    (
        "slot of a stack",
        r#"{id:"minecraft:campfire",Items:[{Slot:1s,id:"minecraft:apple",count:1}]}"#,
        r#"{Items:[{Slot:1b,id:"minecraft:apple",count:1}]}"#,
    ),
    (
        "slot of a stack",
        r#"{id:"minecraft:campfire",Items:[{Slot:1,id:"minecraft:apple",count:1}]}"#,
        r#"{Items:[{Slot:1b,id:"minecraft:apple",count:1}]}"#,
    ),
    (
        "slot of a stack",
        r#"{id:"minecraft:campfire",Items:[{Slot:1L,id:"minecraft:apple",count:1}]}"#,
        r#"{Items:[{Slot:1b,id:"minecraft:apple",count:1}]}"#,
    ),
    (
        "slot of a stack",
        r#"{id:"minecraft:campfire",Items:[{Slot:1.75f,id:"minecraft:apple",count:1}]}"#,
        r#"{Items:[{Slot:1b,id:"minecraft:apple",count:1}]}"#,
    ),
    (
        "slot of a stack",
        r#"{id:"minecraft:campfire",Items:[{Slot:1.75d,id:"minecraft:apple",count:1}]}"#,
        r#"{Items:[{Slot:1b,id:"minecraft:apple",count:1}]}"#,
    ),
    (
        "slot of a stack",
        r#"{id:"minecraft:campfire",Items:[{Slot:-0.5d,id:"minecraft:apple",count:1}]}"#,
        r#"{Items:[{Slot:0b,id:"minecraft:apple",count:1}]}"#,
    ),
    (
        "slot of a stack",
        r#"{id:"minecraft:campfire",Items:[{id:"minecraft:apple",count:1}]}"#,
        r#"{Items:[{Slot:0b,id:"minecraft:apple",count:1}]}"#,
    ),
    (
        "slot of a stack",
        r#"{id:"minecraft:campfire",Items:[{Slot:"1",id:"minecraft:apple",count:1}]}"#,
        r#"{Items:[{Slot:0b,id:"minecraft:apple",count:1}]}"#,
    ),
    (
        "slot of a stack",
        r#"{id:"minecraft:shelf",Items:[{Slot:2,id:"minecraft:apple",count:1}]}"#,
        r#"{align_items_to_bottom:0b,Items:[{Slot:2b,id:"minecraft:apple",count:1}]}"#,
    ),
];

#[test]
fn a_client_gets_no_unknown_key_and_the_save_keeps_them() {
    for &(case, saved, want) in UNKNOWN_KEYS {
        let Some(NbtTag::Compound(mut input)) = parse(&filled(saved)) else {
            panic!("{case}");
        };
        for axis in ["x", "y", "z"] {
            input.put_int(axis, 0);
        }
        let loaded = SavedBlockEntity::read(input.clone(), |_| JigsawFront::default()).entity;
        for (name, tag) in input.child_tags {
            let kept = loaded.saved().get(&name);
            assert!(
                kept.is_some_and(|kept| kept.eq_unordered(&tag)),
                "{case}: the save of {name}: {kept:?}"
            );
        }
        let sent = loaded
            .modelled()
            .expect(case)
            .client_data(TrialSpawnerPhase::Other, corpus());
        let want = parse(&filled(want)).expect(case);
        let sent = NbtTag::Compound(sent);
        assert!(sent.eq_unordered(&want), "{case}: {sent:?} != {want:?}");
    }
}

const NORMAL: &[&str] = &[
    r#"{id:"minecraft:chest",Items:[{Slot:0b,id:"minecraft:apple",count:5}]}"#,
    r#"{id:"minecraft:sign",front_text:{has_glowing_text:0b,color:"black",messages:["a","b","",""]}}"#,
    r#"{id:"minecraft:skull",profile:{name:"Nobody",id:[I;1,2,3,4],properties:[{name:"textures",value:"e30="}]}}"#,
    r#"{id:"minecraft:campfire",Items:[{Slot:0b,id:"minecraft:apple",count:1}]}"#,
    r#"{id:"minecraft:decorated_pot",item:{id:"minecraft:apple",count:1},sherds:{left:{id:"minecraft:brick"}}}"#,
    r#"{id:"minecraft:mob_spawner",SpawnData:{entity:{id:"minecraft:zombie"}}}"#,
];

#[test]
fn normal_data_keeps_no_second_form() {
    for &text in NORMAL {
        let Some(NbtTag::Compound(mut input)) = parse(text) else {
            panic!("{text}");
        };
        for axis in ["x", "y", "z"] {
            input.put_int(axis, 0);
        }
        let entry = loaded(input, text);
        let before = allocations();
        let saved = entry.saved().clone();
        let saved_alone = allocations() - before;
        let copy = entry.clone();
        assert_eq!(allocations() - before - saved_alone, saved_alone, "{text}");
        assert_eq!((copy.saved(), &copy), (&saved, &entry), "{text}");
    }
}

#[test]
fn a_loot_table_takes_the_stack_out_of_the_client_form() {
    let Some(NbtTag::Compound(input)) = parse(
        r#"{id:"minecraft:decorated_pot",x:0,y:0,z:0,item:{id:"minecraft:apple",count:1,secret:1}}"#,
    ) else {
        panic!("a compound");
    };
    let mut entry = loaded(input, "a pot");
    let entry = entry.modelled_mut().expect("a pot");
    entry.set_loot("example:table".to_owned(), 0).unwrap();
    assert_eq!(
        entry
            .client_data(TrialSpawnerPhase::Other, corpus())
            .get("item"),
        None
    );
}

const INVALID_VALUES: &[(&str, &str)] = &[
    (
        r#"{id:"minecraft:vault",shared_data:{connected_players:[[I;1,2],[I;1,2,3,4]]}}"#,
        r"{shared_data:{connected_players:[[I;1,2,3,4]]}}",
    ),
    (
        r#"{id:"minecraft:mob_spawner",SpawnData:5,Delay:7s}"#,
        r"{Delay:7s,MinSpawnDelay:200s,MaxSpawnDelay:800s,SpawnCount:4s,MaxNearbyEntities:6s,RequiredPlayerRange:16s,SpawnRange:4s}",
    ),
    (
        r#"{id:"minecraft:mob_spawner",SpawnData:{entity:{},custom_spawn_rules:5}}"#,
        r"{SPAWNER,SpawnData:{entity:{}}}",
    ),
    (
        r#"{id:"minecraft:skull",profile:5,custom_name:"a"}"#,
        r#"{custom_name:"a"}"#,
    ),
    (
        r#"{id:"minecraft:skull",note_block_sound:5,custom_name:"a"}"#,
        r#"{custom_name:"a"}"#,
    ),
    (
        r#"{id:"minecraft:banner",patterns:[{pattern:5,color:"blue"},{pattern:"minecraft:stripe_top",color:"blue"}]}"#,
        r#"{components:{},patterns:[{pattern:"minecraft:stripe_top",color:"blue"}]}"#,
    ),
    (
        r#"{id:"minecraft:end_gateway",exit_portal:"x",Age:4L}"#,
        r"{Age:4L}",
    ),
    (r#"{id:"minecraft:creaking_heart",creaking:5}"#, "{}"),
    (
        r#"{id:"minecraft:trial_spawner",spawn_data:{secret:1}}"#,
        "{}",
    ),
    (r#"{id:"minecraft:decorated_pot",item:5,sherds:5}"#, "{}"),
    (
        r#"{id:"minecraft:campfire",Items:[5,{Slot:0b,id:"minecraft:apple",count:1}]}"#,
        r#"{Items:[{Slot:0b,id:"minecraft:apple",count:1}]}"#,
    ),
    (
        r#"{id:"minecraft:jigsaw",pool:"Pool"}"#,
        r#"{name:"minecraft:empty",target:"minecraft:empty",pool:"minecraft:empty",final_state:"minecraft:air",joint:"aligned",placement_priority:0,selection_priority:0}"#,
    ),
    (
        r#"{id:"minecraft:skull",custom_name:{text:"t",bold:1b,click_event:{action:"show_dialog",dialog:{type:"mcrs:secret",title:"n"}}}}"#,
        r#"{custom_name:{text:"t",bold:1b}}"#,
    ),
    (
        r#"{id:"minecraft:skull",custom_name:{translate:"x",with:[{text:"t",bold:1b,click_event:{action:"show_dialog",dialog:{type:"mcrs:secret"}}}],hover_event:{action:"show_text",value:{selector:"@p",separator:{text:"s",bold:1b,click_event:{action:"show_dialog",dialog:{type:"mcrs:secret"}}}}}}}"#,
        r#"{custom_name:{translate:"x",with:[{text:"t",bold:1b}],hover_event:{action:"show_text",value:{selector:"@p",separator:{text:"s",bold:1b}}}}}"#,
    ),
    (
        r#"{id:"minecraft:campfire",Items:[{Slot:0b,id:"mcrs:x",count:1}]}"#,
        r"{Items:[]}",
    ),
    (
        r#"{id:"minecraft:campfire",Items:[{Slot:4b,id:"minecraft:apple",count:1}]}"#,
        r"{Items:[]}",
    ),
    (
        r#"{id:"minecraft:campfire",Items:[{Slot:200,id:"minecraft:apple",count:1}]}"#,
        r"{Items:[]}",
    ),
    (
        r#"{id:"minecraft:campfire",Items:[{Slot:-1b,id:"minecraft:apple",count:1}]}"#,
        r"{Items:[]}",
    ),
    (
        r#"{id:"minecraft:campfire",Items:[{Slot:-1,id:"minecraft:apple",count:1}]}"#,
        r"{Items:[]}",
    ),
    (
        r#"{id:"minecraft:campfire",Items:[{Slot:257,id:"minecraft:apple",count:1}]}"#,
        r"{Items:[]}",
    ),
    (
        r#"{id:"minecraft:campfire",Items:[{Slot:-255,id:"minecraft:apple",count:1}]}"#,
        r"{Items:[]}",
    ),
    (
        r#"{id:"minecraft:shelf",Items:[{Slot:3b,id:"minecraft:apple",count:1}]}"#,
        r"{align_items_to_bottom:0b,Items:[]}",
    ),
    (
        r#"{id:"minecraft:campfire",Items:[{Slot:100,id:"minecraft:apple",count:1},{Slot:1,id:"minecraft:apple",count:2}]}"#,
        r#"{Items:[{Slot:1b,id:"minecraft:apple",count:2}]}"#,
    ),
    (
        r#"{id:"minecraft:campfire",Items:[{Slot:1b,id:"minecraft:apple",count:1},{Slot:1,id:"minecraft:apple",count:2}]}"#,
        r#"{Items:[{Slot:1b,id:"minecraft:apple",count:2}]}"#,
    ),
    (
        r#"{id:"minecraft:campfire",Items:[{id:"minecraft:apple",count:1},{id:"minecraft:apple",count:2}]}"#,
        r#"{Items:[{Slot:0b,id:"minecraft:apple",count:2}]}"#,
    ),
    (
        r#"{id:"minecraft:campfire",Items:[{Slot:0b,id:"minecraft:apple",count:1,components:{"mcrs:x":{}}}]}"#,
        r#"{Items:[{Slot:0b,id:"minecraft:apple",count:1}]}"#,
    ),
    (
        r#"{id:"minecraft:campfire",Items:[{Slot:0b,id:"minecraft:apple",count:1,components:5}]}"#,
        r#"{Items:[{Slot:0b,id:"minecraft:apple",count:1}]}"#,
    ),
    (
        r#"{id:"minecraft:decorated_pot",sherds:{left:{id:"mcrs:x"}}}"#,
        r"{sherds:{}}",
    ),
    (
        r#"{id:"minecraft:mob_spawner",SpawnData:{entity:{},custom_spawn_rules:{block_light_limit:"x"}}}"#,
        r"{SPAWNER,SpawnData:{entity:{},custom_spawn_rules:{}}}",
    ),
    (
        r#"{id:"minecraft:banner",components:{"mcrs:x":{}}}"#,
        r"{components:{}}",
    ),
    (
        r#"{id:"minecraft:skull",custom_name:{text:"h",hover_event:{action:"show_item",id:"minecraft:apple",components:{"mcrs:x":{}}}}}"#,
        r#"{custom_name:{text:"h",hover_event:{action:"show_item",id:"minecraft:apple"}}}"#,
    ),
    (
        r#"{id:"minecraft:vault",shared_data:{connected_particles_range:"x"}}"#,
        r"{shared_data:{}}",
    ),
    (
        r#"{id:"minecraft:vault",shared_data:{display_item:{id:"minecraft:apple",count:1,components:{"mcrs:x":{}}}}}"#,
        r"{shared_data:{}}",
    ),
    (
        r#"{id:"minecraft:sign",front_text:{has_glowing_text:0b,color:"black",messages:[HOVERS17,"","",""]},back_text:{has_glowing_text:0b,color:"black",messages:[HOVERS16,"","",""]}}"#,
        r#"{is_waxed:0b,front_text:{has_glowing_text:0b,color:"black",messages:[TRIMMED16,"","",""]},back_text:{has_glowing_text:0b,color:"black",messages:[HOVERS16,"","",""]}}"#,
    ),
];

const UNMODELLED: &[&str] = &[
    r#"{id:"example:unknown",Items:5}"#,
    r#"{Command:"say hi",LastOutput:{secret:"x"}}"#,
];

#[test]
fn a_type_that_is_not_modelled_is_saved_as_it_was() {
    for &saved in UNMODELLED {
        let Some(NbtTag::Compound(mut input)) = parse(saved) else {
            panic!("{saved}");
        };
        for axis in ["x", "y", "z"] {
            input.put_int(axis, 0);
        }
        let entry = loaded(input.clone(), saved);
        assert_eq!(entry, SavedBlockEntity::Kept(input), "{saved}");
    }
}

#[test]
fn an_invalid_value_of_a_sent_key_keeps_the_block_entity_and_the_save() {
    for &(saved, want) in INVALID_VALUES {
        let Some(NbtTag::Compound(mut input)) = parse(&filled(saved)) else {
            panic!("{saved}");
        };
        for axis in ["x", "y", "z"] {
            input.put_int(axis, 0);
        }
        let read = SavedBlockEntity::read(input.clone(), |_| JigsawFront::default());
        assert!(read.fault.is_some(), "{saved}");
        let entry = read.entity;
        for (name, tag) in input.child_tags {
            assert_eq!(entry.saved().get(&name), Some(&tag), "{saved}: {name}");
        }
        let sent = entry
            .modelled()
            .expect(saved)
            .client_data(TrialSpawnerPhase::Other, corpus());
        let want = parse(&filled(want)).expect(want);
        let sent = NbtTag::Compound(sent);
        assert!(sent.eq_unordered(&want), "{saved}: {sent:?} != {want:?}");
    }
}
