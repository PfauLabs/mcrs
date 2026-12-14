use super::defaults::*;
use super::mob::*;
use super::*;
use mcrs_minecraft_biome::DecorationStep::{
    SurfaceStructures, TopLayerModification, UndergroundOres, VegetalDecoration,
};
use mcrs_minecraft_biome::TemperatureModifier;

const DARK_DRY_FOLIAGE_COLOR: i32 = 8082228;
const COLD_WATER_COLOR: i32 = 4020182;
const FROZEN_WATER_COLOR: i32 = 3750089;
const FOREST_MUSIC: SoundKey = sound_event_keys::MUSIC_OVERWORLD_FOREST;
const SWAMP_SKELETON_WEIGHT: u16 = 70;

fn sky_color(temperature: f32) -> i32 {
    let temp = (temperature / 3.0).clamp(-1.0, 1.0);
    hsv_to_rgb(0.62222224 - temp * 0.05, 0.5 + temp * 0.1, 1.0)
}

fn hsv_to_rgb(hue: f32, saturation: f32, value: f32) -> i32 {
    let sextant_position = hue * 6.0;
    let sextant = sextant_position as i32 % 6;
    let fraction = sextant_position - sextant as f32;
    let low = value * (1.0 - saturation);
    let falling = value * (1.0 - fraction * saturation);
    let rising = value * (1.0 - (1.0 - fraction) * saturation);
    let [red, green, blue] = match sextant {
        0 => [value, rising, low],
        1 => [falling, value, low],
        2 => [low, value, rising],
        3 => [low, falling, value],
        4 => [rising, low, value],
        5 => [value, low, falling],
        _ => return 0,
    };
    channel(red) << 16 | channel(green) << 8 | channel(blue)
}

fn channel(component: f32) -> i32 {
    ((component * 255.0) as i32).clamp(0, 255)
}

fn climate(temperature: f32, downfall: f32) -> Draft {
    Draft::new(Precipitation::Present, temperature, downfall)
        .with(SKY_COLOR, HexRgb::of(sky_color(temperature)))
}

fn base_biome(temperature: f32, downfall: f32, mobs: Mobs, generation: Generation) -> Draft {
    climate(temperature, downfall)
        .spawns(mobs.0)
        .generation(generation)
}

fn arid_biome(mobs: Mobs, generation: Generation) -> Draft {
    base_biome(2.0, 0.0, mobs, generation)
        .precipitation(false)
        .with(SNOW_GOLEM_MELTS, true)
}

fn swamp_biome(mobs: Mobs, generation: Generation) -> Draft {
    base_biome(0.8, 0.9, mobs, generation)
        .modified(WATER_FOG_END_DISTANCE, Operation::Multiply, 0.85)
        .music(sound_event_keys::MUSIC_OVERWORLD_SWAMP)
        .with(INCREASED_FIRE_BURNOUT, true)
        .dry_foliage(DARK_DRY_FOLIAGE_COLOR)
        .grass_modifier(GrassColorModifier::Swamp)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum OldGrowthTaiga {
    Pine,
    Spruce,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum JungleKind {
    Regular,
    Sparse,
    Bamboo,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Trees {
    Without,
    With,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PlainsKind {
    Plain,
    Sunflower,
    Snowy,
    IceSpikes,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SavannaKind {
    Plain,
    Plateau,
    Shattered,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    Shallow,
    Deep,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ForestKind {
    Plain,
    Flower,
    Birch,
    TallBirch,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Snow {
    Bare,
    Snowy,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DarkForestKind {
    Dark,
    Pale,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ice {
    Open,
    Frozen,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BeachKind {
    Sandy,
    Snowy,
    Stony,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GroveKind {
    Meadow,
    Cherry,
}

fn overworld_generation() -> Generation {
    let mut g = Generation::default();
    overworld_features(&mut g);
    g
}

pub fn old_growth_taiga(kind: OldGrowthTaiga) -> Draft {
    let mut m = Mobs::default();
    m.taiga_animals();
    let (trees, temperature) = if kind == OldGrowthTaiga::Spruce {
        m.common_spawns();
        (placed_feature_keys::TREES_OLD_GROWTH_SPRUCE_TAIGA, 0.25)
    } else {
        m.cave_spawns();
        m.monsters(100, 25, 0, 100);
        (placed_feature_keys::TREES_OLD_GROWTH_PINE_TAIGA, 0.3)
    };
    let mut g = overworld_generation();
    mossy_stone_block(&mut g);
    ferns(&mut g);
    g.feature(VegetalDecoration, trees);
    default_flowers(&mut g);
    giant_taiga_vegetation(&mut g);
    mushrooms_and_extra_vegetation(&mut g);
    common_berry_bushes(&mut g);
    base_biome(temperature, 0.8, m, g).music(sound_event_keys::MUSIC_OVERWORLD_OLD_GROWTH_TAIGA)
}

pub fn sparse_jungle() -> Draft {
    let mut m = Mobs::default();
    m.base_jungle_spawns().spawn(WOLF, 8, 2, 4);
    base_jungle(0.8, JungleKind::Sparse, m).music(sound_event_keys::MUSIC_OVERWORLD_SPARSE_JUNGLE)
}

pub fn jungle(kind: JungleKind) -> Draft {
    let (panda_weight, ocelot_max_count, sound) = if kind == JungleKind::Bamboo {
        (80, 1, sound_event_keys::MUSIC_OVERWORLD_BAMBOO_JUNGLE)
    } else {
        (1, 3, sound_event_keys::MUSIC_OVERWORLD_JUNGLE)
    };
    let mut m = Mobs::default();
    m.base_jungle_spawns()
        .spawn(PARROT, 40, 1, 2)
        .spawn(PANDA, panda_weight, 1, 2)
        .spawn_as(OCELOT, MobCategory::Monster, 2, 1, ocelot_max_count);
    base_jungle(0.9, kind, m)
        .music(sound)
        .with(INCREASED_FIRE_BURNOUT, true)
}

fn base_jungle(downfall: f32, kind: JungleKind, mobs: Mobs) -> Draft {
    let (trees, melons) = if kind == JungleKind::Sparse {
        (
            placed_feature_keys::TREES_SPARSE_JUNGLE,
            placed_feature_keys::PATCH_MELON_SPARSE,
        )
    } else {
        (
            placed_feature_keys::TREES_JUNGLE,
            placed_feature_keys::PATCH_MELON,
        )
    };
    let mut g = overworld_generation();
    if kind == JungleKind::Bamboo {
        bamboo_vegetation(&mut g);
    } else {
        if kind != JungleKind::Sparse {
            light_bamboo_vegetation(&mut g);
        }
        g.feature(VegetalDecoration, trees);
    }
    warm_flowers(&mut g);
    jungle_grass(&mut g);
    mushrooms_and_extra_vegetation(&mut g);
    jungle_vines(&mut g);
    g.feature(VegetalDecoration, melons);
    base_biome(0.95, downfall, mobs, g)
}

pub fn windswept_hills(trees: Trees) -> Draft {
    let mut m = Mobs::default();
    m.farm_animals().spawn(LLAMA, 5, 4, 6).common_spawns();
    let mut g = overworld_generation();
    if trees == Trees::With {
        mountain_forest_trees(&mut g);
    } else {
        mountain_trees(&mut g);
    }
    bushes(&mut g);
    default_vegetation(&mut g);
    mountain_ores(&mut g);
    base_biome(0.2, 0.3, m, g)
}

pub fn desert() -> Draft {
    let mut m = Mobs::default();
    m.desert_spawns();
    let mut g = Generation::default();
    fossil_decoration(&mut g);
    overworld_features(&mut g);
    default_flowers(&mut g);
    default_grass(&mut g);
    desert_vegetation(&mut g);
    default_mushrooms(&mut g);
    desert_extra_vegetation(&mut g);
    desert_extra_decoration(&mut g);
    arid_biome(m, g).music(sound_event_keys::MUSIC_OVERWORLD_DESERT)
}

pub fn plains(kind: PlainsKind) -> Draft {
    let mut m = Mobs::default();
    let mut g = overworld_generation();
    let spikes = kind == PlainsKind::IceSpikes;
    let biome = if matches!(kind, PlainsKind::Snowy | PlainsKind::IceSpikes) {
        m.snowy_spawns(!spikes)
            .spawn(FROSTBITE, if spikes { 25 } else { 10 }, 4, 4);
        if spikes {
            g.features(
                SurfaceStructures,
                &[
                    placed_feature_keys::ICE_SPIKE,
                    placed_feature_keys::ICE_PATCH,
                ],
            );
        }
        snowy_trees(&mut g);
        default_flowers(&mut g);
        default_grass(&mut g);
        climate(0.0, 0.5).with(CREATURE_WORLD_GEN_SPAWN_PROBABILITY, 0.07)
    } else {
        m.plains_spawns();
        plain_grass(&mut g);
        if kind == PlainsKind::Sunflower {
            g.feature(VegetalDecoration, placed_feature_keys::PATCH_SUNFLOWER);
        } else {
            bushes(&mut g);
        }
        plain_vegetation(&mut g);
        climate(0.8, 0.4)
    };
    mushrooms_and_extra_vegetation(&mut g);
    biome.spawns(m.0).generation(g)
}

pub fn mushroom_fields() -> Draft {
    let mut m = Mobs::default();
    m.mooshroom_spawns();
    let mut g = overworld_generation();
    mushroom_field_vegetation(&mut g);
    near_water_vegetation(&mut g);
    base_biome(0.9, 1.0, m, g)
        .with(INCREASED_FIRE_BURNOUT, true)
        .with(CAN_PILLAGER_PATROL_SPAWN, false)
}

pub fn savanna(kind: SavannaKind) -> Draft {
    let mut g = overworld_generation();
    if kind == SavannaKind::Shattered {
        shattered_savanna_trees(&mut g);
        default_flowers(&mut g);
        shattered_savanna_grass(&mut g);
    } else {
        savanna_grass(&mut g);
        savanna_trees(&mut g);
        warm_flowers(&mut g);
        savanna_extra_grass(&mut g);
    }
    mushrooms_and_extra_vegetation(&mut g);
    let mut m = Mobs::default();
    m.farm_animals()
        .spawn(HORSE, 1, 2, 6)
        .spawn(DONKEY, 1, 1, 1)
        .spawn(ARMADILLO, 10, 2, 3)
        .common_spawn_with_zombie_horse();
    if kind == SavannaKind::Plateau {
        m.spawn(LLAMA, 8, 4, 4).spawn(WOLF, 8, 4, 8);
    }
    arid_biome(m, g)
}

pub fn badlands(trees: Trees) -> Draft {
    let mut m = Mobs::default();
    m.farm_animals().common_spawns().spawn(ARMADILLO, 6, 1, 2);
    let mut g = Generation::default();
    global_overworld_generation(&mut g);
    default_ores(&mut g);
    extra_gold(&mut g);
    default_soft_disks(&mut g);
    let creature_spawn_probability = if trees == Trees::With {
        m.spawn(WOLF, 2, 4, 8);
        badlands_trees(&mut g);
        0.04
    } else {
        0.03
    };
    badland_grass(&mut g);
    default_mushrooms(&mut g);
    badland_extra_vegetation(&mut g);
    arid_biome(m, g)
        .with(
            CREATURE_WORLD_GEN_SPAWN_PROBABILITY,
            creature_spawn_probability,
        )
        .music(sound_event_keys::MUSIC_OVERWORLD_BADLANDS)
        .foliage(10387789)
        .grass(9470285)
}

fn base_ocean(mobs: Mobs, generation: Generation) -> Draft {
    base_biome(0.5, 0.5, mobs, generation)
        .background_music(BackgroundMusic::overworld_with_underwater())
}

fn base_ocean_generation() -> Generation {
    let mut g = overworld_generation();
    ocean_vegetation(&mut g);
    g
}

pub fn cold_ocean(depth: Depth) -> Draft {
    let mut m = Mobs::default();
    m.ocean_spawns(3, 4, 15)
        .spawn(SALMON, 15, 1, 5)
        .spawn(NAUTILUS, 2, 1, 1);
    let mut g = base_ocean_generation();
    let seagrass = if depth == Depth::Deep {
        placed_feature_keys::SEAGRASS_DEEP_COLD
    } else {
        placed_feature_keys::SEAGRASS_COLD
    };
    g.feature(VegetalDecoration, seagrass);
    cold_ocean_extra_vegetation(&mut g);
    base_ocean(m, g).water(COLD_WATER_COLOR)
}

pub fn ocean(depth: Depth) -> Draft {
    let mut m = Mobs::default();
    m.ocean_spawns(1, 4, 10)
        .spawn(DOLPHIN, 1, 1, 2)
        .spawn(NAUTILUS, 5, 1, 1);
    let mut g = base_ocean_generation();
    let seagrass = if depth == Depth::Deep {
        placed_feature_keys::SEAGRASS_DEEP
    } else {
        placed_feature_keys::SEAGRASS_NORMAL
    };
    g.feature(VegetalDecoration, seagrass);
    cold_ocean_extra_vegetation(&mut g);
    base_ocean(m, g)
}

pub fn lukewarm_ocean(depth: Depth) -> Draft {
    let mut m = Mobs::default();
    let seagrass = if depth == Depth::Deep {
        m.ocean_spawns(8, 4, 8);
        placed_feature_keys::SEAGRASS_DEEP_WARM
    } else {
        m.ocean_spawns(10, 2, 15);
        placed_feature_keys::SEAGRASS_WARM
    };
    m.spawn(PUFFERFISH, 5, 1, 3)
        .spawn(TROPICAL_FISH, 25, 8, 8)
        .spawn(DOLPHIN, 2, 1, 2)
        .spawn(NAUTILUS, 5, 1, 1);
    let mut g = base_ocean_generation();
    g.feature(VegetalDecoration, seagrass);
    lukewarm_kelp(&mut g);
    base_ocean(m, g)
        .with(WATER_FOG_COLOR, HexRgb::of(-16509389))
        .water(4566514)
}

pub fn warm_ocean() -> Draft {
    let mut m = Mobs::default();
    m.spawn(PUFFERFISH, 15, 1, 3)
        .spawn(NAUTILUS, 5, 1, 1)
        .warm_ocean_spawns(10, 4);
    let mut g = base_ocean_generation();
    g.features(
        VegetalDecoration,
        &[
            placed_feature_keys::WARM_OCEAN_VEGETATION,
            placed_feature_keys::SEAGRASS_WARM,
            placed_feature_keys::SEA_PICKLE,
        ],
    );
    base_ocean(m, g)
        .with(WATER_FOG_COLOR, HexRgb::of(-16507085))
        .water(4445678)
}

pub fn frozen_ocean(depth: Depth) -> Draft {
    let mut m = Mobs::default();
    m.spawn(SQUID, 1, 1, 4)
        .spawn(SALMON, 15, 1, 5)
        .spawn(POLAR_BEAR, 1, 1, 2)
        .spawn(NAUTILUS, 2, 1, 1)
        .common_spawns()
        .spawn(DROWNED, 5, 1, 1)
        .spawn(FROSTBITE, 25, 4, 4)
        .spawn(STRAY, 95, 4, 4);
    let mut g = Generation::default();
    icebergs(&mut g);
    overworld_features(&mut g);
    blue_ice(&mut g);
    ocean_vegetation(&mut g);
    base_biome(if depth == Depth::Deep { 0.5 } else { 0.0 }, 0.5, m, g)
        .temperature_modifier(TemperatureModifier::Frozen)
        .water(FROZEN_WATER_COLOR)
}

pub fn forest(kind: ForestKind) -> Draft {
    let mut m = Mobs::default();
    m.farm_animals().common_spawns();
    let mut g = overworld_generation();
    let music = if kind == ForestKind::Flower {
        g.features(
            VegetalDecoration,
            &[
                placed_feature_keys::FLOWER_FOREST_FLOWERS,
                placed_feature_keys::TREES_FLOWER_FOREST,
                placed_feature_keys::FLOWER_FLOWER_FOREST,
            ],
        );
        default_grass(&mut g);
        m.spawn(RABBIT, 4, 2, 3);
        sound_event_keys::MUSIC_OVERWORLD_FLOWER_FOREST
    } else {
        forest_flowers(&mut g);
        if !matches!(kind, ForestKind::Birch | ForestKind::TallBirch) {
            other_birch_trees(&mut g);
            m.spawn(WOLF, 5, 4, 4);
        } else {
            birch_forest_flowers(&mut g);
            if kind == ForestKind::TallBirch {
                tall_birch_trees(&mut g);
            } else {
                birch_trees(&mut g);
            }
        }
        bushes(&mut g);
        default_flowers(&mut g);
        forest_grass(&mut g);
        FOREST_MUSIC
    };
    mushrooms_and_extra_vegetation(&mut g);
    let (temperature, downfall) = if matches!(kind, ForestKind::Birch | ForestKind::TallBirch) {
        (0.6, 0.6)
    } else {
        (0.7, 0.8)
    };
    base_biome(temperature, downfall, m, g).music(music)
}

pub fn taiga(snow: Snow) -> Draft {
    let mut m = Mobs::default();
    m.taiga_animals().common_spawns();
    let mut g = overworld_generation();
    ferns(&mut g);
    taiga_trees(&mut g);
    default_flowers(&mut g);
    taiga_grass(&mut g);
    default_extra_vegetation(&mut g);
    let (temperature, downfall, water) = if snow == Snow::Snowy {
        rare_berry_bushes(&mut g);
        (-0.5, 0.4, COLD_WATER_COLOR)
    } else {
        common_berry_bushes(&mut g);
        (0.25, 0.8, Draft::NORMAL_WATER_COLOR)
    };
    base_biome(temperature, downfall, m, g).water(water)
}

pub fn dark_forest(kind: DarkForestKind) -> Draft {
    let mut m = Mobs::default();
    m.common_spawns();
    let mut g = overworld_generation();
    let biome = climate(0.7, 0.8);
    let biome = if kind == DarkForestKind::Pale {
        g.features(
            VegetalDecoration,
            &[
                placed_feature_keys::PALE_GARDEN_VEGETATION,
                placed_feature_keys::PALE_MOSS_PATCH,
                placed_feature_keys::PALE_GARDEN_FLOWERS,
                placed_feature_keys::FLOWER_PALE_GARDEN,
            ],
        );
        forest_grass(&mut g);
        biome
            .with(SKY_COLOR, HexRgb::of(-4605511))
            .with(FOG_COLOR, HexRgb::of(-8292496))
            .with(WATER_FOG_COLOR, HexRgb::of(-11179648))
            .background_music(BackgroundMusic::default())
            .with(MUSIC_VOLUME, 0.0)
            .water(7768221)
            .foliage(8883574)
            .grass(7832178)
            .dry_foliage(10528412)
    } else {
        m.farm_animals();
        g.feature(
            VegetalDecoration,
            placed_feature_keys::DARK_FOREST_VEGETATION,
        );
        forest_flowers(&mut g);
        default_flowers(&mut g);
        forest_grass(&mut g);
        default_mushrooms(&mut g);
        leaf_litter_patch(&mut g);
        biome
            .music(FOREST_MUSIC)
            .dry_foliage(DARK_DRY_FOLIAGE_COLOR)
            .grass_modifier(GrassColorModifier::DarkForest)
    };
    default_extra_vegetation(&mut g);
    biome.spawns(m.0).generation(g)
}

pub fn swamp() -> Draft {
    let mut m = Mobs::default();
    m.farm_animals().swamp_spawns(SWAMP_SKELETON_WEIGHT);
    let mut g = Generation::default();
    fossil_decoration(&mut g);
    global_overworld_generation(&mut g);
    default_ores(&mut g);
    swamp_clay_disk(&mut g);
    swamp_vegetation(&mut g);
    default_mushrooms(&mut g);
    swamp_extra_vegetation(&mut g);
    g.feature(VegetalDecoration, placed_feature_keys::SEAGRASS_SWAMP);
    swamp_biome(m, g)
        .with(WATER_FOG_COLOR, HexRgb::of(-14474473))
        .water(6388580)
        .foliage(6975545)
}

pub fn mangrove_swamp() -> Draft {
    let mut m = Mobs::default();
    m.swamp_spawns(SWAMP_SKELETON_WEIGHT)
        .spawn(TROPICAL_FISH, 25, 8, 8);
    let mut g = Generation::default();
    fossil_decoration(&mut g);
    global_overworld_generation(&mut g);
    default_ores(&mut g);
    mangrove_swamp_disks(&mut g);
    mangrove_swamp_vegetation(&mut g);
    mangrove_swamp_extra_vegetation(&mut g);
    swamp_biome(m, g)
        .with(FOG_COLOR, HexRgb::of(-4138753))
        .with(WATER_FOG_COLOR, HexRgb::of(-11699616))
        .water(3832426)
        .foliage(9285927)
}

pub fn river(ice: Ice) -> Draft {
    let mut m = Mobs::default();
    m.spawn(SQUID, 2, 1, 4)
        .spawn(SALMON, 5, 1, 5)
        .common_spawns();
    let mut g = overworld_generation();
    water_trees(&mut g);
    bushes(&mut g);
    default_vegetation(&mut g);
    let (temperature, water) = if ice == Ice::Frozen {
        m.spawn(DROWNED, 1, 1, 1)
            .spawn(FROSTBITE, 25, 4, 4)
            .spawn(STRAY, 95, 4, 4);
        (0.0, FROZEN_WATER_COLOR)
    } else {
        m.spawn(DROWNED, 100, 1, 1);
        g.feature(VegetalDecoration, placed_feature_keys::SEAGRASS_RIVER);
        (0.5, Draft::NORMAL_WATER_COLOR)
    };
    base_biome(temperature, 0.5, m, g)
        .background_music(BackgroundMusic::overworld_with_underwater())
        .water(water)
}

pub fn beach(kind: BeachKind) -> Draft {
    let mut m = Mobs::default();
    let (temperature, downfall, water) = match kind {
        BeachKind::Snowy => (0.05, 0.3, COLD_WATER_COLOR),
        BeachKind::Stony => (0.2, 0.3, Draft::NORMAL_WATER_COLOR),
        BeachKind::Sandy => {
            m.spawn(TURTLE, 5, 2, 5);
            (0.8, 0.4, Draft::NORMAL_WATER_COLOR)
        }
    };
    m.common_spawns();
    let mut g = overworld_generation();
    default_vegetation(&mut g);
    base_biome(temperature, downfall, m, g).water(water)
}

pub fn the_void() -> Draft {
    let mut g = Generation::default();
    g.feature(
        TopLayerModification,
        placed_feature_keys::VOID_START_PLATFORM,
    );
    base_biome(0.5, 0.5, Mobs::none(), g).precipitation(false)
}

pub fn meadow_or_cherry_grove(kind: GroveKind) -> Draft {
    let mut m = Mobs::default();
    let mut g = overworld_generation();
    plain_grass(&mut g);
    let biome = climate(0.5, 0.8);
    let biome = if kind == GroveKind::Cherry {
        m.spawn(PIG, 1, 1, 2);
        cherry_grove_vegetation(&mut g);
        biome
            .with(WATER_FOG_COLOR, HexRgb::of(-10635281))
            .music(sound_event_keys::MUSIC_OVERWORLD_CHERRY_GROVE)
            .water(6141935)
            .foliage(11983713)
            .grass(11983713)
    } else {
        m.spawn(DONKEY, 1, 1, 2);
        meadow_vegetation(&mut g);
        biome
            .music(sound_event_keys::MUSIC_OVERWORLD_MEADOW)
            .water(937679)
    };
    m.spawn(RABBIT, 2, 2, 6)
        .spawn(SHEEP, 2, 2, 4)
        .common_spawns();
    mountain_ores(&mut g);
    biome.spawns(m.0).generation(g)
}

pub fn dappled_forest() -> Draft {
    let mut g = overworld_generation();
    g.feature(VegetalDecoration, placed_feature_keys::TREES_DAPPLED_FOREST);
    dappled_forest_vegetation(&mut g);
    forest_grass(&mut g);
    let mut m = Mobs::default();
    m.farm_animals()
        .common_spawns()
        .spawn(RABBIT, 4, 2, 4)
        .spawn(FOX, 4, 2, 4);
    base_biome(0.6, 0.6, m, g)
        .music(FOREST_MUSIC)
        .with(SKY_COLOR, HexRgb::of(8168447))
        .with(FOG_COLOR, HexRgb::of(13424866))
        .with(WATER_FOG_COLOR, HexRgb::of(3625300))
        .water(3625300)
        .foliage(15109680)
        .grass(14641191)
        .dry_foliage(9189892)
}

pub fn peaks(sound: SoundKey, frostbite_weight: u16) -> Draft {
    let mut m = Mobs::default();
    m.spawn(GOAT, 5, 1, 3)
        .spawn(FROSTBITE, frostbite_weight, 4, 4)
        .spawn(STRAY, 95, 4, 4)
        .common_spawns();
    let mut g = overworld_generation();
    frozen_springs(&mut g);
    mountain_ores(&mut g);
    base_biome(-0.7, 0.9, m, g)
        .with(INCREASED_FIRE_BURNOUT, true)
        .music(sound)
}

pub fn stony_peaks() -> Draft {
    let mut m = Mobs::default();
    m.common_spawns();
    let mut g = overworld_generation();
    mountain_ores(&mut g);
    base_biome(1.0, 0.3, m, g).music(sound_event_keys::MUSIC_OVERWORLD_STONY_PEAKS)
}

pub fn snowy_slopes() -> Draft {
    let mut m = Mobs::default();
    m.spawn(RABBIT, 4, 2, 3)
        .spawn(GOAT, 5, 1, 3)
        .spawn(FROSTBITE, 10, 4, 4)
        .spawn(STRAY, 95, 4, 4)
        .common_spawns();
    let mut g = overworld_generation();
    frozen_springs(&mut g);
    pumpkin_patches(&mut g);
    mountain_ores(&mut g);
    base_biome(-0.3, 0.9, m, g)
        .music(sound_event_keys::MUSIC_OVERWORLD_SNOWY_SLOPES)
        .with(INCREASED_FIRE_BURNOUT, true)
}

pub fn grove() -> Draft {
    let mut m = Mobs::default();
    m.spawn(WOLF, 1, 1, 1)
        .spawn(RABBIT, 8, 2, 3)
        .spawn(FOX, 4, 2, 4)
        .common_spawns();
    let mut g = overworld_generation();
    frozen_springs(&mut g);
    grove_trees(&mut g);
    pumpkin_patches(&mut g);
    mountain_ores(&mut g);
    base_biome(-0.2, 0.8, m, g).music(sound_event_keys::MUSIC_OVERWORLD_GROVE)
}

pub fn sulfur_caves() -> Draft {
    let mut m = Mobs::default();
    m.spawn(BAT, 10, 8, 8)
        .spawn(SULFUR_CUBE, 100, 2, 4)
        .spawn(CREEPER, 50, 2, 2)
        .spawn(SKELETON, 50, 2, 2)
        .spawn(SLIME, 25, 1, 1)
        .spawn(CAVE_SPIDER, 20, 1, 1)
        .spawn(ZOMBIE, 50, 2, 2)
        .spawn(ENDERMAN, 10, 1, 1)
        .spawn(WITCH, 1, 1, 1)
        .spawn(ZOMBIE_VILLAGER, 5, 1, 1);
    let mut g = overworld_generation();
    plain_grass(&mut g);
    sulfur_caves_features(&mut g);
    base_biome(0.8, 0.4, m, g)
        .with(FOG_COLOR, HexRgb::of(-7555023))
        .music(sound_event_keys::MUSIC_OVERWORLD_SULFUR_CAVES)
        .with(WATER_FOG_COLOR, HexRgb::of(-15248324))
        .water(-13320311)
        .grass(11249231)
}

pub fn ice_caves() -> Draft {
    const ICE_CAVES_COLOR: i32 = 0x14559b;
    let mut m = Mobs::default();
    m.spawn(BAT, 10, 8, 8)
        .spawn(CREEPER, 100, 4, 4)
        .spawn(SKELETON, 90, 4, 4)
        .spawn(STRAY, 10, 4, 4)
        .spawn(FROSTBITE, 50, 4, 4)
        .spawn(SLIME, 100, 4, 4)
        .spawn(SPIDER, 100, 4, 4)
        .spawn(ZOMBIE, 50, 4, 4)
        .spawn(ENDERMAN, 10, 1, 4)
        .spawn(WITCH, 5, 1, 1)
        .spawn(ZOMBIE_VILLAGER, 5, 1, 1)
        .spawn(GLOW_SQUID, 10, 2, 4);
    let mut g = Generation::default();
    default_carvers_and_lakes(&mut g);
    default_crystal_formations(&mut g);
    default_monster_room(&mut g);
    g.feature(UndergroundOres, placed_feature_keys::ORE_TUFF);
    ice_caves_ores(&mut g);
    default_soft_disks(&mut g);
    ice_caves_features(&mut g);
    default_springs(&mut g);
    surface_freezing(&mut g);
    base_biome(0.0, 0.0, m, g)
        .music(sound_event_keys::MUSIC_OVERWORLD_SULFUR_CAVES)
        .with(FOG_COLOR, HexRgb::of(ICE_CAVES_COLOR))
        .with(WATER_FOG_COLOR, HexRgb::of(ICE_CAVES_COLOR))
        .water(ICE_CAVES_COLOR)
}

pub fn lush_caves() -> Draft {
    let mut m = Mobs::default();
    m.spawn(AXOLOTL, 10, 4, 6)
        .spawn(TROPICAL_FISH, 25, 8, 8)
        .common_spawns();
    let mut g = Generation::default();
    global_overworld_generation(&mut g);
    plain_grass(&mut g);
    default_ores(&mut g);
    lush_caves_special_ores(&mut g);
    default_soft_disks(&mut g);
    lush_caves_vegetation_features(&mut g);
    base_biome(0.5, 0.5, m, g).music(sound_event_keys::MUSIC_OVERWORLD_LUSH_CAVES)
}

pub fn dripstone_caves() -> Draft {
    let mut m = Mobs::default();
    m.dripstone_caves_spawns();
    let mut g = Generation::default();
    global_overworld_generation(&mut g);
    default_ores_with_large_copper_blobs(&mut g);
    default_soft_disks(&mut g);
    cave_plains_vegetation(&mut g);
    dripstone(&mut g);
    base_biome(0.8, 0.4, m, g).music(sound_event_keys::MUSIC_OVERWORLD_DRIPSTONE_CAVES)
}

pub fn deep_dark() -> Draft {
    let mut g = Generation::default();
    default_carvers(&mut g);
    default_crystal_formations(&mut g);
    default_monster_room(&mut g);
    default_underground_variety(&mut g);
    surface_freezing(&mut g);
    default_ores(&mut g);
    default_soft_disks(&mut g);
    cave_plains_vegetation(&mut g);
    sculk(&mut g);
    base_biome(0.8, 0.4, Mobs::none(), g).music(sound_event_keys::MUSIC_OVERWORLD_DEEP_DARK)
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_fixtures::fixture;
    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize)]
    struct Artefact {
        hsv_to_rgb: Vec<[String; 4]>,
    }

    #[test]
    fn colours_match_the_artefact() {
        let artefact: Artefact = serde_json::from_str(&fixture("numeric").text()).unwrap();
        assert!(
            !artefact.hsv_to_rgb.is_empty(),
            "the section hsv_to_rgb has rows"
        );
        for [hue, saturation, value, expected] in &artefact.hsv_to_rgb {
            let [hue, saturation, value] = [hue, saturation, value]
                .map(|hex| f32::from_bits(u32::from_str_radix(hex, 16).unwrap()));
            let expected: i32 = expected.parse().unwrap();
            assert_eq!(
                hsv_to_rgb(hue, saturation, value),
                expected,
                "{hue} {saturation} {value}"
            );
        }
    }
}
