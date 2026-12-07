use std::hint::black_box;
use std::io::Cursor;

use criterion::Criterion;
use criterion::criterion_group;
use mcrs_minecraft_fixtures::fixture;
use mcrs_minecraft_item_component::ItemTemplate;
use mcrs_minecraft_item_stack::HashScratch;
use mcrs_minecraft_item_stack::NameLookup;
use mcrs_minecraft_item_stack::NameTable;
use mcrs_minecraft_item_stack::hash_stack;
use mcrs_minecraft_item_stack::read_saved;
use mcrs_minecraft_item_stack::read_wire;
use mcrs_minecraft_item_stack::write_saved;
use mcrs_minecraft_item_stack::write_wire;
use mcrs_minecraft_nbt::nbt_read_helper::NbtReadHelper;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_test_alloc::CountingAllocator;
use mcrs_test_alloc::allocations;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

const COMPONENT_TYPES: [&str; 110] = [
    "custom_data",
    "max_stack_size",
    "max_damage",
    "damage",
    "unbreakable",
    "use_effects",
    "custom_name",
    "minimum_attack_charge",
    "damage_type",
    "item_name",
    "item_model",
    "lore",
    "rarity",
    "enchantments",
    "can_place_on",
    "can_break",
    "attribute_modifiers",
    "custom_model_data",
    "tooltip_display",
    "repair_cost",
    "creative_slot_lock",
    "enchantment_glint_override",
    "intangible_projectile",
    "food",
    "consumable",
    "use_remainder",
    "use_cooldown",
    "damage_resistant",
    "tool",
    "weapon",
    "attack_range",
    "enchantable",
    "equippable",
    "repairable",
    "glider",
    "tooltip_style",
    "death_protection",
    "blocks_attacks",
    "piercing_weapon",
    "kinetic_weapon",
    "attack_animation",
    "interact_animation",
    "additional_trade_cost",
    "block_transformer",
    "villager_food",
    "stored_enchantments",
    "dye",
    "dyed_color",
    "map_id",
    "map_decorations",
    "map_post_processing",
    "charged_projectiles",
    "bundle_contents",
    "potion_contents",
    "potion_duration_scale",
    "suspicious_stew_effects",
    "writable_book_content",
    "written_book_content",
    "trim",
    "debug_stick_state",
    "entity_data",
    "bucket_entity_data",
    "block_entity_data",
    "instrument",
    "provides_trim_material",
    "ominous_bottle_amplifier",
    "jukebox_playable",
    "provides_banner_patterns",
    "recipes",
    "lodestone_tracker",
    "firework_explosion",
    "fireworks",
    "profile",
    "note_block_sound",
    "banner_patterns",
    "base_color",
    "pot_decorations",
    "container",
    "block_state",
    "bees",
    "sulfur_cube_content",
    "lock",
    "container_loot",
    "break_sound",
    "compostable",
    "cooking_fuel",
    "brewing_fuel",
    "mob_visibility",
    "villager/variant",
    "wolf/variant",
    "wolf/sound_variant",
    "wolf/collar",
    "fox/variant",
    "salmon/size",
    "parrot/variant",
    "tropical_fish/pattern",
    "tropical_fish/base_color",
    "tropical_fish/pattern_color",
    "mooshroom/variant",
    "rabbit/variant",
    "pig/variant",
    "pig/sound_variant",
    "cow/variant",
    "cow/sound_variant",
    "chicken/variant",
    "chicken/sound_variant",
    "zombie_nautilus/variant",
    "frog/variant",
    "horse/variant",
    "painting/variant",
];

const CHANGED_RECORDS: [(&str, &str); 7] = [
    ("cmd_empty", "custom_model_data"),
    ("cmd_full", "custom_model_data"),
    ("block_state_empty", "block_state"),
    ("block_state_one", "block_state"),
    ("lodestone_default", "lodestone_tracker"),
    ("lodestone_full", "lodestone_tracker"),
    ("lodestone_explicit", "lodestone_tracker"),
];

const OLDER_RECORDS: [(&str, &str); 5] = [
    ("tooltip_default", "tooltip_display"),
    ("tooltip_full", "tooltip_display"),
    ("food_min", "food"),
    ("food_full", "food"),
    ("item_model", "item_model"),
];

const HOLDERS: [(&str, &str); 9] = [
    ("piercing_weapon_default", "piercing_weapon"),
    ("piercing_weapon_explicit", "piercing_weapon"),
    ("piercing_weapon_full", "piercing_weapon"),
    ("trim_ref", "trim"),
    ("trim_inline", "trim"),
    ("trim_mixed", "trim"),
    ("instrument_ref", "instrument"),
    ("instrument_inline", "instrument"),
    ("instrument_inline_full", "instrument"),
];

const ITEMS: [(u16, &str); 9] = [
    (0, "air"),
    (1, "stone"),
    (678, "shulker_box"),
    (1030, "apple"),
    (1032, "arrow"),
    (1035, "diamond"),
    (1036, "emerald"),
    (1073, "diamond_sword"),
    (1418, "firework_rocket"),
];

struct Names;

impl Names {
    fn entries(table: NameTable) -> Vec<(u16, &'static str)> {
        let indexed = |paths: &[&'static str]| -> Vec<(u16, &'static str)> {
            (0..).zip(paths.iter().copied()).collect()
        };
        match table {
            NameTable::Item => ITEMS.to_vec(),
            NameTable::Enchantment => vec![(33, "sharpness"), (40, "unbreaking")],
            NameTable::Attribute => vec![(1, "armor"), (3, "attack_damage"), (30, "scale")],
            NameTable::Block => indexed(&["stone", "dirt"]),
            NameTable::BlockTag => indexed(&["mineable/pickaxe"]),
            NameTable::ComponentType => indexed(&COMPONENT_TYPES),
            NameTable::MapDecorationType => indexed(&["player", "red_x", "target_x", "banner_red"]),
            NameTable::SoundEvent => vec![
                (50, "item.armor.equip_generic"),
                (52, "item.armor.equip_iron"),
                (653, "entity.item.break"),
                (999, "item.shears.snip"),
            ],
            NameTable::EntityType => vec![(11, "bee"), (30, "cow"), (103, "pig"), (156, "zombie")],
            NameTable::EntityTypeTag => indexed(&["skeletons"]),
            NameTable::MobEffect => indexed(&["speed", "slowness", "haste"]),
            NameTable::Potion => vec![(0, "water"), (13, "swiftness")],
            NameTable::TrimMaterial => indexed(&["amethyst"]),
            NameTable::TrimPattern => indexed(&["bolt", "coast"]),
            NameTable::Instrument => vec![(4, "ponder_goat_horn")],
            NameTable::BannerPattern => vec![(4, "creeper")],
            NameTable::PaintingVariant => vec![(0, "alban"), (1, "aztec"), (24, "kebab")],
            _ => Vec::new(),
        }
    }
}

impl NameLookup for Names {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        if name.namespace() != "minecraft" {
            return None;
        }
        Self::entries(table)
            .into_iter()
            .find(|(_, path)| *path == name.path())
            .map(|(id, _)| id)
    }

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        let (_, path) = Self::entries(table)
            .into_iter()
            .find(|(entry, _)| *entry == id)?;
        ResourceLocation::new("minecraft", path).ok()
    }
}

struct Recorded {
    wire: Vec<u8>,
    saved: NbtCompound,
    stack: ItemTemplate,
}

fn unhex(hex: &str) -> Vec<u8> {
    let digits: Vec<char> = hex.chars().filter(|digit| !digit.is_whitespace()).collect();
    digits
        .chunks(2)
        .map(|pair| {
            let pair: String = pair.iter().collect();
            u8::from_str_radix(&pair, 16).expect("the golden holds hex digits")
        })
        .collect()
}

fn recorded() -> Vec<Recorded> {
    let records = fixture("item_records").text();
    let holders = fixture("item_holders").text();
    let sources: [(&str, &str, Vec<(&'static str, &'static str)>); 2] = [
        (
            &records,
            " = ",
            CHANGED_RECORDS
                .iter()
                .chain(&OLDER_RECORDS)
                .copied()
                .collect(),
        ),
        (&holders, " ", HOLDERS.to_vec()),
    ];
    let mut cases = Vec::new();
    for (golden, separator, names) in sources {
        for (case, kind) in names {
            let field = |name: &str| -> String {
                let prefix = format!("{case} {name}{separator}");
                golden
                    .lines()
                    .find_map(|line| line.strip_prefix(&prefix))
                    .expect("the golden has the field")
                    .to_owned()
            };
            let type_id = COMPONENT_TYPES
                .iter()
                .position(|path| *path == kind)
                .and_then(|id| u8::try_from(id).ok())
                .expect("the kind has a type id below 128");
            let wire = [unhex("01 01 01 00"), vec![type_id], unhex(&field("wire"))].concat();
            let nbt =
                NbtTag::deserialize(&mut NbtReadHelper::new(Cursor::new(unhex(&field("nbt")))))
                    .expect("the golden holds one NBT value");
            let mut patch = NbtCompound::new();
            patch.put(&format!("minecraft:{kind}"), nbt);
            let mut saved = NbtCompound::new();
            saved.put("id", NbtTag::String("minecraft:stone".into()));
            saved.put("components", NbtTag::Compound(patch));
            let stack = read_saved(&saved, &Names).expect("the game saved a valid component");
            cases.push(Recorded { wire, saved, stack });
        }
    }
    cases
}

fn per_stack(cases: &[Recorded], mut operation: impl FnMut(&Recorded)) -> f64 {
    for case in cases {
        operation(case);
    }
    let before = allocations();
    for case in cases {
        operation(case);
    }
    (allocations() - before) as f64 / cases.len() as f64
}

fn report(cases: &[Recorded]) {
    let mut output = Vec::new();
    let mut scratch = HashScratch::default();
    let rows = [
        (
            "wire read",
            per_stack(cases, |case| {
                let mut input = case.wire.as_slice();
                black_box(read_wire(&mut input, &Names).expect("the wire reads"));
            }),
        ),
        (
            "wire write",
            per_stack(cases, |case| {
                output.clear();
                write_wire(Some(&case.stack), &Names, &mut output).expect("the stack writes");
            }),
        ),
        (
            "saved read",
            per_stack(cases, |case| {
                black_box(read_saved(&case.saved, &Names).expect("the saved form reads"));
            }),
        ),
        (
            "saved write",
            per_stack(cases, |case| {
                black_box(write_saved(&case.stack, &Names).expect("the stack saves"));
            }),
        ),
        (
            "hash",
            per_stack(cases, |case| {
                black_box(hash_stack(Some(&case.stack), &Names, &mut scratch).expect("it hashes"));
            }),
        ),
    ];
    println!("allocations per stack over {} recorded stacks", cases.len());
    for (operation, allocated) in rows {
        println!("{operation:>12}: {allocated:.2}");
    }
}

fn codecs(criterion: &mut Criterion) {
    let cases = recorded();
    report(&cases);
    let mut group = criterion.benchmark_group("item_stack");
    group.bench_function("wire_read", |bench| {
        bench.iter(|| {
            for case in &cases {
                let mut input = case.wire.as_slice();
                black_box(read_wire(&mut input, &Names).expect("the wire reads"));
            }
        });
    });
    group.bench_function("wire_write", |bench| {
        let mut output = Vec::new();
        bench.iter(|| {
            for case in &cases {
                output.clear();
                write_wire(Some(&case.stack), &Names, &mut output).expect("the stack writes");
            }
        });
    });
    group.bench_function("saved_read", |bench| {
        bench.iter(|| {
            for case in &cases {
                black_box(read_saved(&case.saved, &Names).expect("the saved form reads"));
            }
        });
    });
    group.bench_function("saved_write", |bench| {
        bench.iter(|| {
            for case in &cases {
                black_box(write_saved(&case.stack, &Names).expect("the stack saves"));
            }
        });
    });
    group.bench_function("hash", |bench| {
        let mut scratch = HashScratch::default();
        bench.iter(|| {
            for case in &cases {
                black_box(hash_stack(Some(&case.stack), &Names, &mut scratch).expect("it hashes"));
            }
        });
    });
    group.finish();
}

criterion_group! {
    name = benches;
    config = Criterion::default().sample_size(20);
    targets = codecs
}
criterion::criterion_main!(benches);
