use super::defaults::*;
use super::mob::*;
use super::*;
use mcrs_minecraft_biome::DecorationStep::{
    LocalModifications, SurfaceStructures, UndergroundDecoration, VegetalDecoration,
};
use mcrs_minecraft_biome_file::PlacedFeatureKey;
use mcrs_minecraft_particle_key::particle_type_keys::ParticleType;

#[derive(Serialize)]
struct AmbientSounds {
    #[serde(rename = "loop")]
    looped: SoundKey,
    mood: AmbientMood,
    additions: AmbientAdditions,
}

#[derive(Serialize)]
struct AmbientMood {
    sound: SoundKey,
    tick_delay: i32,
    block_search_extent: i32,
    offset: f64,
}

#[derive(Serialize)]
struct AmbientAdditions {
    sound: SoundKey,
    tick_chance: f64,
}

#[derive(Serialize)]
struct AmbientParticle {
    particle: Particle,
    probability: f32,
}

#[derive(Serialize)]
struct Particle {
    #[serde(rename = "type")]
    kind: &'static str,
}

fn ambient_sounds(looped: SoundKey, mood: SoundKey, additions: SoundKey) -> AmbientSounds {
    AmbientSounds {
        looped,
        mood: AmbientMood {
            sound: mood,
            tick_delay: 6000,
            block_search_extent: 8,
            offset: 2.0,
        },
        additions: AmbientAdditions {
            sound: additions,
            tick_chance: 0.0111,
        },
    }
}

fn ambient_particle(particle: ParticleType, probability: f32) -> AmbientParticle {
    AmbientParticle {
        particle: Particle {
            kind: particle.as_static_str(),
        },
        probability,
    }
}

macro_rules! nether_biome {
    ($music:ident, $looped:ident, $mood:ident, $additions:ident, $fog_color:expr, $mobs:expr, $generation:expr) => {
        base_biome($mobs, $generation)
            .with(FOG_COLOR, HexRgb::of($fog_color))
            .music(sound_event_keys::$music)
            .modified(
                AMBIENT_SOUNDS,
                Operation::Override,
                ambient_sounds(
                    sound_event_keys::$looped,
                    sound_event_keys::$mood,
                    sound_event_keys::$additions,
                ),
            )
    };
}

fn base_biome(mobs: Mobs, generation: Generation) -> Draft {
    Draft::new(Precipitation::Absent, 2.0, 0.0)
        .spawns(mobs.0)
        .generation(generation)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NetherFire {
    Plain,
    Soul,
}

fn nether_generation(
    fire: NetherFire,
    patches: &[PlacedFeatureKey],
    ores: &[PlacedFeatureKey],
) -> Generation {
    let mut g = Generation::default();
    g.carver(carver_keys::NETHER_CAVE)
        .feature(VegetalDecoration, placed_feature_keys::SPRING_LAVA)
        .features(
            UndergroundDecoration,
            &[
                placed_feature_keys::SPRING_OPEN,
                placed_feature_keys::PATCH_FIRE,
            ],
        );
    if fire == NetherFire::Soul {
        g.feature(UndergroundDecoration, placed_feature_keys::PATCH_SOUL_FIRE);
    }
    g.features(
        UndergroundDecoration,
        &[
            placed_feature_keys::GLOWSTONE_EXTRA,
            placed_feature_keys::GLOWSTONE,
        ],
    )
    .features(UndergroundDecoration, patches)
    .features(
        UndergroundDecoration,
        &[
            placed_feature_keys::ORE_MAGMA,
            placed_feature_keys::SPRING_CLOSED,
        ],
    )
    .features(UndergroundDecoration, ores);
    nether_default_ores(&mut g);
    g
}

pub fn nether_wastes() -> Draft {
    let mut m = Mobs::default();
    m.spawn(GHAST, 50, 4, 4)
        .spawn(ZOMBIFIED_PIGLIN, 100, 4, 4)
        .spawn(MAGMA_CUBE, 2, 4, 4)
        .spawn(ENDERMAN, 1, 4, 4)
        .spawn(PIGLIN, 15, 4, 4)
        .spawn(STRIDER, 60, 1, 2);
    let mut g = nether_generation(
        NetherFire::Soul,
        &[
            placed_feature_keys::BROWN_MUSHROOM_NETHER,
            placed_feature_keys::RED_MUSHROOM_NETHER,
        ],
        &[],
    );
    default_mushrooms(&mut g);
    nether_biome!(
        MUSIC_NETHER_NETHER_WASTES,
        AMBIENT_NETHER_WASTES_LOOP,
        AMBIENT_NETHER_WASTES_MOOD,
        AMBIENT_NETHER_WASTES_ADDITIONS,
        -13432824,
        m,
        g
    )
}

pub fn soul_sand_valley() -> Draft {
    let mut m = Mobs::default();
    m.spawn(SKELETON, 20, 5, 5)
        .spawn(GHAST, 50, 4, 4)
        .spawn(ENDERMAN, 1, 4, 4)
        .spawn(STRIDER, 60, 1, 2);
    for mob in [SKELETON, GHAST, ENDERMAN, STRIDER] {
        m.cost(mob, 0.7, 0.15);
    }
    let mut g = nether_generation(
        NetherFire::Soul,
        &[placed_feature_keys::PATCH_CRIMSON_ROOTS],
        &[placed_feature_keys::ORE_SOUL_SAND],
    );
    g.feature(LocalModifications, placed_feature_keys::BASALT_PILLAR);
    nether_biome!(
        MUSIC_NETHER_SOUL_SAND_VALLEY,
        AMBIENT_SOUL_SAND_VALLEY_LOOP,
        AMBIENT_SOUL_SAND_VALLEY_MOOD,
        AMBIENT_SOUL_SAND_VALLEY_ADDITIONS,
        -14989499,
        m,
        g
    )
    .modified(
        AMBIENT_PARTICLES,
        Operation::Append,
        [ambient_particle(ParticleType::Ash, 0.00625)],
    )
}

pub fn basalt_deltas() -> Draft {
    let mut m = Mobs::default();
    m.spawn(GHAST, 40, 1, 1)
        .spawn(MAGMA_CUBE, 100, 2, 5)
        .spawn(STRIDER, 60, 1, 2);
    let mut g = Generation::default();
    g.carver(carver_keys::NETHER_CAVE)
        .features(
            SurfaceStructures,
            &[
                placed_feature_keys::DELTA,
                placed_feature_keys::SMALL_BASALT_COLUMNS,
                placed_feature_keys::LARGE_BASALT_COLUMNS,
            ],
        )
        .features(
            UndergroundDecoration,
            &[
                placed_feature_keys::BASALT_BLOBS,
                placed_feature_keys::BLACKSTONE_BLOBS,
                placed_feature_keys::SPRING_DELTA,
                placed_feature_keys::PATCH_FIRE,
                placed_feature_keys::PATCH_SOUL_FIRE,
                placed_feature_keys::GLOWSTONE_EXTRA,
                placed_feature_keys::GLOWSTONE,
                placed_feature_keys::BROWN_MUSHROOM_NETHER,
                placed_feature_keys::RED_MUSHROOM_NETHER,
                placed_feature_keys::ORE_MAGMA,
                placed_feature_keys::SPRING_CLOSED_DOUBLE,
                placed_feature_keys::ORE_GOLD_DELTAS,
                placed_feature_keys::ORE_QUARTZ_DELTAS,
            ],
        );
    ancient_debris(&mut g);
    nether_biome!(
        MUSIC_NETHER_BASALT_DELTAS,
        AMBIENT_BASALT_DELTAS_LOOP,
        AMBIENT_BASALT_DELTAS_MOOD,
        AMBIENT_BASALT_DELTAS_ADDITIONS,
        -9937040,
        m,
        g
    )
    .modified(
        AMBIENT_PARTICLES,
        Operation::Append,
        [ambient_particle(ParticleType::WhiteAsh, 0.118093334)],
    )
}

pub fn crimson_forest() -> Draft {
    let mut m = Mobs::default();
    m.spawn(ZOMBIFIED_PIGLIN, 1, 2, 4)
        .spawn(HOGLIN, 9, 3, 4)
        .spawn(PIGLIN, 5, 3, 4)
        .spawn(STRIDER, 60, 1, 2);
    let mut g = nether_generation(NetherFire::Plain, &[], &[]);
    default_mushrooms(&mut g);
    g.features(
        VegetalDecoration,
        &[
            placed_feature_keys::WEEPING_VINES,
            placed_feature_keys::CRIMSON_FUNGI,
            placed_feature_keys::CRIMSON_FOREST_VEGETATION,
        ],
    );
    nether_biome!(
        MUSIC_NETHER_CRIMSON_FOREST,
        AMBIENT_CRIMSON_FOREST_LOOP,
        AMBIENT_CRIMSON_FOREST_MOOD,
        AMBIENT_CRIMSON_FOREST_ADDITIONS,
        -13434109,
        m,
        g
    )
    .modified(
        AMBIENT_PARTICLES,
        Operation::Append,
        [ambient_particle(ParticleType::CrimsonSpore, 0.025)],
    )
}

pub fn warped_forest() -> Draft {
    let mut m = Mobs::default();
    m.spawn(ENDERMAN, 1, 4, 4)
        .spawn(STRIDER, 60, 1, 2)
        .cost(ENDERMAN, 1.0, 0.12);
    let mut g = nether_generation(NetherFire::Soul, &[], &[]);
    default_mushrooms(&mut g);
    g.features(
        VegetalDecoration,
        &[
            placed_feature_keys::WARPED_FUNGI,
            placed_feature_keys::WARPED_FOREST_VEGETATION,
            placed_feature_keys::NETHER_SPROUTS,
            placed_feature_keys::TWISTING_VINES,
        ],
    );
    nether_biome!(
        MUSIC_NETHER_WARPED_FOREST,
        AMBIENT_WARPED_FOREST_LOOP,
        AMBIENT_WARPED_FOREST_MOOD,
        AMBIENT_WARPED_FOREST_ADDITIONS,
        -15071974,
        m,
        g
    )
    .modified(
        AMBIENT_PARTICLES,
        Operation::Append,
        [ambient_particle(ParticleType::WarpedSpore, 0.01428)],
    )
}
