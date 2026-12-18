use bevy::prelude::*;
use glam::{DVec3, Vec3};
use mcrs_minecraft_client_options::ParticleLevel;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_mesh_block::block::BlockInfo;
use mcrs_minecraft_mesh_format::tint::{Tint, fixed_colors};
use mcrs_minecraft_resource_set::atlas::SpriteRegistry;
use mcrs_voxel::BlockPos;

pub const MAX_PARTICLES: usize = 4096;

const BLOCK_CHIP_GRAVITY: f32 = 0.04;
const BLOCK_CHIP_DRAG: f32 = 0.98;
const BLOCK_CHIP_SHADE: f32 = 0.6;
const BLOCK_CHIP_MIN_LIFETIME: f32 = 4.0;
const BLOCK_CHIP_MAX_LIFETIME: f32 = 40.0;
const MAX_STEP_TICKS: f32 = 2.0;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParticleSettings {
    pub level: ParticleLevel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticlePriority {
    Essential,
    Decorative,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockChipSprite {
    pub atlas_array: u8,
    pub atlas_layer: u16,
    pub uv_min: [f32; 2],
    pub uv_max: [f32; 2],
    pub tint: [f32; 3],
}

impl BlockChipSprite {
    #[must_use]
    pub const fn full_tile(atlas_array: u8, atlas_layer: u16, tint: [f32; 3]) -> Self {
        Self {
            atlas_array,
            atlas_layer,
            uv_min: [0.0, 0.0],
            uv_max: [1.0, 1.0],
            tint,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParticleKind {
    BlockChip {
        atlas_array: u8,
        atlas_layer: u16,
        uv_min: [f32; 2],
        uv_max: [f32; 2],
    },
    Splash,
    Bubble {
        water_surface_y: Option<f64>,
    },
    Rain,
    Crit {
        enchanted: bool,
    },
    DamageIndicator,
    SweepAttack,
    Poof,
    Smoke,
    Flame,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    pub kind: ParticleKind,
    pub pos: DVec3,
    pub velocity: Vec3,
    pub gravity: f32,
    pub drag: f32,
    pub size: f32,
    pub color: [f32; 3],
    pub alpha: f32,
    pub light: f32,
    pub age: f32,
    pub lifetime: f32,
}

#[derive(Resource, Clone, Debug, Default)]
pub struct ParticlePool {
    particles: Vec<Particle>,
    settings: ParticleSettings,
    filter_counter: u64,
    evict_cursor: usize,
    revision: u64,
}

impl ParticlePool {
    #[must_use]
    pub fn len(&self) -> usize {
        self.particles.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.particles.is_empty()
    }

    #[must_use]
    pub fn particles(&self) -> &[Particle] {
        &self.particles
    }

    pub fn set_level(&mut self, level: ParticleLevel) {
        self.settings.level = level;
    }

    #[must_use]
    pub fn level(&self) -> ParticleLevel {
        self.settings.level
    }

    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn clear(&mut self) {
        if !self.particles.is_empty() {
            self.particles.clear();
            self.evict_cursor = 0;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    fn should_spawn(&mut self, priority: ParticlePriority) -> bool {
        match self.settings.level {
            ParticleLevel::All => true,
            ParticleLevel::Decreased => match priority {
                ParticlePriority::Essential => true,
                ParticlePriority::Decorative => {
                    let ticket = self.filter_counter;
                    self.filter_counter = ticket.wrapping_add(1);
                    ticket.is_multiple_of(3)
                }
            },
            ParticleLevel::Minimal => match priority {
                ParticlePriority::Essential => {
                    let ticket = self.filter_counter;
                    self.filter_counter = ticket.wrapping_add(1);
                    ticket.is_multiple_of(4)
                }
                ParticlePriority::Decorative => false,
            },
        }
    }

    pub fn push(&mut self, priority: ParticlePriority, particle: Particle) -> bool {
        if !self.should_spawn(priority) {
            return false;
        }
        self.push_unfiltered(particle);
        true
    }

    pub fn push_unfiltered(&mut self, particle: Particle) {
        if self.particles.len() < MAX_PARTICLES {
            self.particles.push(particle);
        } else {
            let slot = self.evict_cursor % MAX_PARTICLES;
            if let Some(target) = self.particles.get_mut(slot) {
                *target = particle;
            }
            self.evict_cursor = (slot + 1) % MAX_PARTICLES;
        }
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn step_ticks(&mut self, dt_ticks: f32) {
        self.step_with_ground(dt_ticks, |_| false);
    }

    pub fn step_with_ground(&mut self, dt_ticks: f32, solid_at: impl Fn(BlockPos) -> bool) {
        if dt_ticks <= 0.0 || !dt_ticks.is_finite() || self.particles.is_empty() {
            return;
        }
        let dt = dt_ticks.min(MAX_STEP_TICKS);
        self.particles.retain_mut(|particle| {
            particle.age += dt;
            if particle.age >= particle.lifetime {
                return false;
            }
            particle.velocity.y -= particle.gravity * dt;
            let next = particle.pos + (particle.velocity * dt).as_dvec3();
            let block = BlockPos::new(
                next.x.floor() as i32,
                next.y.floor() as i32,
                next.z.floor() as i32,
            );
            if particle.velocity.y < 0.0 && solid_at(block) {
                particle.pos.x = next.x;
                particle.pos.z = next.z;
                particle.pos.y = f64::from(block.y + 1) + 0.01;
                particle.velocity.y = 0.0;
                particle.velocity.x *= 0.7;
                particle.velocity.z *= 0.7;
            } else {
                particle.pos = next;
            }
            if let ParticleKind::Bubble {
                water_surface_y: Some(surface),
            } = particle.kind
                && particle.pos.y >= surface
            {
                return false;
            }
            let drag = particle.drag.powf(dt);
            particle.velocity *= drag;
            true
        });
        if self.evict_cursor >= self.particles.len() {
            self.evict_cursor = 0;
        }
        self.revision = self.revision.wrapping_add(1);
    }
}

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed ^ 0x9E37_79B9_7F4A_7C15)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn unit(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }

    fn signed(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
}

fn direction_face_index(face: Direction) -> usize {
    match face {
        Direction::Down => 0,
        Direction::Up => 1,
        Direction::North => 2,
        Direction::South => 3,
        Direction::West => 4,
        Direction::East => 5,
    }
}

fn unpack_rgb(hex: u32) -> [f32; 3] {
    [
        ((hex >> 16) & 0xFF) as f32 / 255.0,
        ((hex >> 8) & 0xFF) as f32 / 255.0,
        (hex & 0xFF) as f32 / 255.0,
    ]
}

fn resolve_tint(tint: Tint, biome_tint: &impl Fn(Tint) -> [f32; 3]) -> [f32; 3] {
    match tint {
        Tint::None => [1.0, 1.0, 1.0],
        Tint::Fixed(index) => {
            let colors = fixed_colors();
            colors
                .get(usize::from(index))
                .copied()
                .map_or([1.0, 1.0, 1.0], unpack_rgb)
        }
        Tint::Grass | Tint::Foliage | Tint::DryFoliage | Tint::Water => biome_tint(tint),
    }
}

#[must_use]
pub fn block_chip_sprite_from_info(
    info: &BlockInfo,
    sprites: &SpriteRegistry,
    face: Option<Direction>,
    biome_tint: impl Fn(Tint) -> [f32; 3],
) -> Option<BlockChipSprite> {
    let preferred = face.unwrap_or(Direction::Up);
    let picked = if let Some(particle) = info.particle {
        Some(particle)
    } else if let Some(cube) = info.cube.as_ref() {
        let cube_face = cube
            .get(direction_face_index(preferred))
            .or_else(|| cube.first())?;
        Some((cube_face.sprite, cube_face.tint))
    } else if !info.quads.is_empty() {
        let quad = info
            .quads
            .iter()
            .find(|quad| quad.facing == preferred)
            .or_else(|| info.quads.first())?;
        Some((quad.sprite, quad.tint))
    } else if let Some(quad) = info
        .quads_of(0)
        .find(|quad| quad.facing == preferred)
        .or_else(|| info.quads_of(0).next())
    {
        Some((quad.sprite, quad.tint))
    } else {
        info.fluid.map(|fluid| {
            let tint = if fluid.lava { Tint::None } else { Tint::Water };
            (fluid.still, tint)
        })
    }?;
    let sprite = sprites.sprite(picked.0)?;
    let tint = resolve_tint(picked.1, &biome_tint);
    Some(BlockChipSprite::full_tile(sprite.array, sprite.layer, tint))
}

fn chip_sub_uv(sprite: BlockChipSprite, rng: &mut Rng) -> ([f32; 2], [f32; 2]) {
    let span_u = sprite.uv_max[0] - sprite.uv_min[0];
    let span_v = sprite.uv_max[1] - sprite.uv_min[1];
    let du = span_u * 0.25;
    let dv = span_v * 0.25;
    let cell_u = (rng.next_u64() % 13) as f32 / 16.0;
    let cell_v = (rng.next_u64() % 13) as f32 / 16.0;
    let u0 = sprite.uv_min[0] + cell_u * span_u;
    let v0 = sprite.uv_min[1] + cell_v * span_v;
    ([u0, v0], [u0 + du, v0 + dv])
}

fn chip_lifetime(rng: &mut Rng) -> f32 {
    (4.0 / (rng.unit() * 0.9 + 0.1)).clamp(BLOCK_CHIP_MIN_LIFETIME, BLOCK_CHIP_MAX_LIFETIME)
}

fn chip_color(tint: [f32; 3]) -> [f32; 3] {
    [
        tint[0] * BLOCK_CHIP_SHADE,
        tint[1] * BLOCK_CHIP_SHADE,
        tint[2] * BLOCK_CHIP_SHADE,
    ]
}

pub fn spawn_block_break_chips(
    pool: &mut ParticlePool,
    pos: BlockPos,
    sprite: BlockChipSprite,
    seed: u64,
) {
    let mut rng = Rng::new(seed);
    let origin = DVec3::new(f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
    let color = chip_color(sprite.tint);
    for ix in 0..4u8 {
        for iy in 0..4u8 {
            for iz in 0..4u8 {
                let ox = (f32::from(ix) + 0.5) / 4.0;
                let oy = (f32::from(iy) + 0.5) / 4.0;
                let oz = (f32::from(iz) + 0.5) / 4.0;
                let (uv_min, uv_max) = chip_sub_uv(sprite, &mut rng);
                let vel = Vec3::new(
                    (ox - 0.5) * 0.25 + rng.signed() * 0.06,
                    (oy - 0.5) * 0.25 + 0.10 + rng.unit() * 0.08,
                    (oz - 0.5) * 0.25 + rng.signed() * 0.06,
                );
                let particle = Particle {
                    kind: ParticleKind::BlockChip {
                        atlas_array: sprite.atlas_array,
                        atlas_layer: sprite.atlas_layer,
                        uv_min,
                        uv_max,
                    },
                    pos: origin + DVec3::new(f64::from(ox), f64::from(oy), f64::from(oz)),
                    velocity: vel,
                    gravity: BLOCK_CHIP_GRAVITY,
                    drag: BLOCK_CHIP_DRAG,
                    size: 0.1 + rng.unit() * 0.1,
                    color,
                    alpha: 1.0,
                    light: 1.0,
                    age: 0.0,
                    lifetime: chip_lifetime(&mut rng),
                };
                let _ = pool.push(ParticlePriority::Essential, particle);
            }
        }
    }
}

pub fn spawn_block_hit_chips(
    pool: &mut ParticlePool,
    pos: BlockPos,
    face: Direction,
    sprite: BlockChipSprite,
    seed: u64,
) {
    let mut rng = Rng::new(seed);
    let normal = face.normal();
    let origin = DVec3::new(f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
    let color = chip_color(sprite.tint);
    let mut ox = 0.1 + rng.unit() * 0.8;
    let mut oy = 0.1 + rng.unit() * 0.8;
    let mut oz = 0.1 + rng.unit() * 0.8;
    match face {
        Direction::Down => oy = -0.1,
        Direction::Up => oy = 1.1,
        Direction::North => oz = -0.1,
        Direction::South => oz = 1.1,
        Direction::West => ox = -0.1,
        Direction::East => ox = 1.1,
    }
    let (uv_min, uv_max) = chip_sub_uv(sprite, &mut rng);
    let vel = Vec3::new(
        normal.x as f32 * 0.06 + rng.signed() * 0.04,
        normal.y as f32 * 0.06 + 0.04 + rng.unit() * 0.04,
        normal.z as f32 * 0.06 + rng.signed() * 0.04,
    );
    let particle = Particle {
        kind: ParticleKind::BlockChip {
            atlas_array: sprite.atlas_array,
            atlas_layer: sprite.atlas_layer,
            uv_min,
            uv_max,
        },
        pos: origin + DVec3::new(f64::from(ox), f64::from(oy), f64::from(oz)),
        velocity: vel,
        gravity: BLOCK_CHIP_GRAVITY,
        drag: BLOCK_CHIP_DRAG,
        size: 0.06 + rng.unit() * 0.06,
        color,
        alpha: 1.0,
        light: 1.0,
        age: 0.0,
        lifetime: chip_lifetime(&mut rng) * 0.5,
    };
    let _ = pool.push(ParticlePriority::Essential, particle);
}

pub fn spawn_water_splash(
    pool: &mut ParticlePool,
    pos: DVec3,
    velocity: Vec3,
    count: usize,
    seed: u64,
) {
    let mut rng = Rng::new(seed);
    for _ in 0..count {
        let spread = Vec3::new(
            rng.signed() * 0.18,
            0.12 + rng.unit() * 0.2,
            rng.signed() * 0.18,
        );
        let particle = Particle {
            kind: ParticleKind::Splash,
            pos: pos
                + DVec3::new(
                    f64::from(rng.signed() * 0.25),
                    0.0,
                    f64::from(rng.signed() * 0.25),
                ),
            velocity: velocity * 0.35 + spread,
            gravity: 0.04,
            drag: 0.98,
            size: 0.14 + rng.unit() * 0.1,
            color: [1.0, 1.0, 1.0],
            alpha: 0.9,
            light: 1.0,
            age: 0.0,
            lifetime: 8.0 + rng.unit() * 14.0,
        };
        let _ = pool.push(ParticlePriority::Decorative, particle);
    }
}

pub fn spawn_underwater_bubble(
    pool: &mut ParticlePool,
    pos: DVec3,
    velocity: Vec3,
    water_surface_y: Option<f64>,
    seed: u64,
) {
    let mut rng = Rng::new(seed);
    let particle = Particle {
        kind: ParticleKind::Bubble { water_surface_y },
        pos: pos
            + DVec3::new(
                f64::from(rng.signed() * 0.15),
                f64::from(rng.signed() * 0.1),
                f64::from(rng.signed() * 0.15),
            ),
        velocity: Vec3::new(
            velocity.x * 0.2 + rng.signed() * 0.02,
            velocity.y * 0.2 + 0.06 + rng.unit() * 0.04,
            velocity.z * 0.2 + rng.signed() * 0.02,
        ),
        gravity: -0.004,
        drag: 0.85,
        size: 0.12 + rng.unit() * 0.08,
        color: [1.0, 1.0, 1.0],
        alpha: 0.9,
        light: 1.0,
        age: 0.0,
        lifetime: 12.0 + rng.unit() * 24.0,
    };
    let _ = pool.push(ParticlePriority::Decorative, particle);
}

pub fn spawn_rain_splash(pool: &mut ParticlePool, pos: DVec3, seed: u64) {
    let mut rng = Rng::new(seed);
    let particle = Particle {
        kind: ParticleKind::Rain,
        pos,
        velocity: Vec3::new(
            rng.signed() * 0.04,
            0.05 + rng.unit() * 0.06,
            rng.signed() * 0.04,
        ),
        gravity: 0.04,
        drag: 0.95,
        size: 0.1 + rng.unit() * 0.06,
        color: [0.75, 0.85, 1.0],
        alpha: 0.8,
        light: 1.0,
        age: 0.0,
        lifetime: 4.0 + rng.unit() * 8.0,
    };
    let _ = pool.push(ParticlePriority::Decorative, particle);
}

pub fn spawn_crit(
    pool: &mut ParticlePool,
    pos: DVec3,
    velocity: Vec3,
    count: usize,
    enchanted: bool,
    seed: u64,
) {
    let mut rng = Rng::new(seed);
    let color = if enchanted {
        [0.45, 0.95, 1.0]
    } else {
        [1.0, 0.85, 0.35]
    };
    for _ in 0..count {
        let particle = Particle {
            kind: ParticleKind::Crit { enchanted },
            pos: pos
                + DVec3::new(
                    f64::from(rng.signed() * 0.3),
                    f64::from(rng.signed() * 0.3),
                    f64::from(rng.signed() * 0.3),
                ),
            velocity: velocity
                + Vec3::new(
                    rng.signed() * 0.25,
                    0.08 + rng.unit() * 0.2,
                    rng.signed() * 0.25,
                ),
            gravity: 0.02,
            drag: 0.7,
            size: 0.18 + rng.unit() * 0.1,
            color,
            alpha: 1.0,
            light: 1.0,
            age: 0.0,
            lifetime: 8.0 + rng.unit() * 12.0,
        };
        let _ = pool.push(ParticlePriority::Essential, particle);
    }
}

pub fn spawn_damage_indicator(pool: &mut ParticlePool, pos: DVec3, count: usize, seed: u64) {
    let mut rng = Rng::new(seed);
    for _ in 0..count {
        let particle = Particle {
            kind: ParticleKind::DamageIndicator,
            pos: pos
                + DVec3::new(
                    f64::from(rng.signed() * 0.15),
                    f64::from(rng.signed() * 0.15),
                    f64::from(rng.signed() * 0.15),
                ),
            velocity: Vec3::new(
                rng.signed() * 0.12,
                0.08 + rng.unit() * 0.12,
                rng.signed() * 0.12,
            ),
            gravity: 0.015,
            drag: 0.88,
            size: 0.22 + rng.unit() * 0.06,
            color: [1.0, 1.0, 1.0],
            alpha: 1.0,
            light: 1.0,
            age: 0.0,
            lifetime: 12.0 + rng.unit() * 10.0,
        };
        let _ = pool.push(ParticlePriority::Essential, particle);
    }
}

pub fn spawn_sweep(pool: &mut ParticlePool, pos: DVec3, scale: f32, seed: u64) {
    let mut rng = Rng::new(seed);
    let particle = Particle {
        kind: ParticleKind::SweepAttack,
        pos,
        velocity: Vec3::ZERO,
        gravity: 0.0,
        drag: 1.0,
        size: (1.0 - scale * 0.5).clamp(0.5, 1.5) * (0.9 + rng.unit() * 0.2),
        color: [0.95, 0.95, 0.95],
        alpha: 1.0,
        light: 1.0,
        age: 0.0,
        lifetime: 4.0,
    };
    let _ = pool.push(ParticlePriority::Essential, particle);
}

pub fn spawn_poof(pool: &mut ParticlePool, pos: DVec3, spread: Vec3, count: usize, seed: u64) {
    let mut rng = Rng::new(seed);
    for _ in 0..count {
        let shade = 0.8 + rng.unit() * 0.2;
        let particle = Particle {
            kind: ParticleKind::Poof,
            pos: pos
                + DVec3::new(
                    f64::from(rng.signed() * spread.x),
                    f64::from(rng.unit() * spread.y),
                    f64::from(rng.signed() * spread.z),
                ),
            velocity: Vec3::new(
                rng.signed() * 0.04,
                0.02 + rng.unit() * 0.04,
                rng.signed() * 0.04,
            ),
            gravity: -0.004,
            drag: 0.9,
            size: 0.24 + rng.unit() * 0.16,
            color: [shade, shade, shade],
            alpha: 0.95,
            light: 1.0,
            age: 0.0,
            lifetime: 10.0 + rng.unit() * 14.0,
        };
        let _ = pool.push(ParticlePriority::Essential, particle);
    }
}

pub fn spawn_smoke(pool: &mut ParticlePool, pos: DVec3, velocity: Vec3, count: usize, seed: u64) {
    let mut rng = Rng::new(seed);
    for _ in 0..count {
        let shade = 0.25 + rng.unit() * 0.2;
        let particle = Particle {
            kind: ParticleKind::Smoke,
            pos: pos
                + DVec3::new(
                    f64::from(rng.signed() * 0.1),
                    f64::from(rng.unit() * 0.1),
                    f64::from(rng.signed() * 0.1),
                ),
            velocity: velocity
                + Vec3::new(
                    rng.signed() * 0.02,
                    0.04 + rng.unit() * 0.04,
                    rng.signed() * 0.02,
                ),
            gravity: -0.003,
            drag: 0.96,
            size: 0.18 + rng.unit() * 0.12,
            color: [shade, shade, shade],
            alpha: 0.9,
            light: 1.0,
            age: 0.0,
            lifetime: 14.0 + rng.unit() * 20.0,
        };
        let _ = pool.push(ParticlePriority::Decorative, particle);
    }
}

pub fn spawn_flame(pool: &mut ParticlePool, pos: DVec3, velocity: Vec3, seed: u64) {
    let mut rng = Rng::new(seed);
    let particle = Particle {
        kind: ParticleKind::Flame,
        pos,
        velocity: velocity
            + Vec3::new(
                rng.signed() * 0.01,
                0.01 + rng.unit() * 0.015,
                rng.signed() * 0.01,
            ),
        gravity: 0.0,
        drag: 0.96,
        size: 0.14 + rng.unit() * 0.06,
        color: [1.0, 1.0, 1.0],
        alpha: 1.0,
        light: 1.0,
        age: 0.0,
        lifetime: 8.0 + rng.unit() * 12.0,
    };
    let _ = pool.push(ParticlePriority::Decorative, particle);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn particle_pool_enforces_cap_and_respects_minimal_setting() {
        let mut pool = ParticlePool::default();
        let sprite = BlockChipSprite::full_tile(0, 7, [0.45, 0.78, 0.25]);
        for i in 0..200u64 {
            spawn_block_break_chips(&mut pool, BlockPos::new(i as i32, 64, 0), sprite, i + 1);
        }
        assert_eq!(pool.len(), MAX_PARTICLES);
        assert!(pool.len() <= MAX_PARTICLES);

        let mut decreased = ParticlePool::default();
        decreased.set_level(ParticleLevel::Decreased);
        for i in 0..90u64 {
            spawn_rain_splash(&mut decreased, DVec3::new(i as f64, 64.0, 0.0), i + 1);
        }
        assert!(
            !decreased.is_empty() && decreased.len() <= 35,
            "decreased decorative count was {}",
            decreased.len()
        );

        let mut minimal = ParticlePool::default();
        minimal.set_level(ParticleLevel::Minimal);
        for i in 0..100u64 {
            spawn_rain_splash(&mut minimal, DVec3::new(i as f64, 64.0, 0.0), i + 1);
            spawn_underwater_bubble(
                &mut minimal,
                DVec3::new(i as f64, 60.0, 0.0),
                Vec3::ZERO,
                Some(63.0),
                i + 101,
            );
        }
        assert_eq!(minimal.len(), 0);

        spawn_block_break_chips(&mut minimal, BlockPos::new(0, 64, 0), sprite, 42);
        assert!(
            !minimal.is_empty() && minimal.len() < 64,
            "minimal essential block break chips count was {}",
            minimal.len()
        );
    }

    #[test]
    fn block_break_chips_sample_four_by_four_sub_uv_from_block_sprite_and_tint() {
        let mut pool = ParticlePool::default();
        let tint = [0.49, 0.74, 0.28];
        let sprite = BlockChipSprite {
            atlas_array: 1,
            atlas_layer: 42,
            uv_min: [0.25, 0.5],
            uv_max: [0.75, 1.0],
            tint,
        };
        spawn_block_break_chips(&mut pool, BlockPos::new(3, 65, -2), sprite, 12345);
        assert_eq!(pool.len(), 64);

        let expected_du = (sprite.uv_max[0] - sprite.uv_min[0]) * 0.25;
        let expected_dv = (sprite.uv_max[1] - sprite.uv_min[1]) * 0.25;
        let expected_color = chip_color(tint);
        for particle in pool.particles() {
            assert_eq!(particle.color, expected_color);
            assert!((particle.gravity - 0.04).abs() < 1e-6);
            assert!((particle.drag - 0.98).abs() < 1e-6);
            assert!((4.0..=40.0).contains(&particle.lifetime));
            match particle.kind {
                ParticleKind::BlockChip {
                    atlas_array,
                    atlas_layer,
                    uv_min,
                    uv_max,
                } => {
                    assert_eq!(atlas_array, 1);
                    assert_eq!(atlas_layer, 42);
                    assert!(uv_min[0] >= sprite.uv_min[0] - 1e-6);
                    assert!(uv_max[0] <= sprite.uv_max[0] + 1e-6);
                    assert!(uv_min[1] >= sprite.uv_min[1] - 1e-6);
                    assert!(uv_max[1] <= sprite.uv_max[1] + 1e-6);
                    assert!(((uv_max[0] - uv_min[0]) - expected_du).abs() < 1e-5);
                    assert!(((uv_max[1] - uv_min[1]) - expected_dv).abs() < 1e-5);
                }
                other => panic!("expected BlockChip, got {other:?}"),
            }
        }
    }

    #[test]
    fn bubble_pops_at_water_surface_and_particles_expire() {
        let mut pool = ParticlePool::default();
        spawn_underwater_bubble(
            &mut pool,
            DVec3::new(0.0, 62.9, 0.0),
            Vec3::new(0.0, 0.2, 0.0),
            Some(63.0),
            7,
        );
        assert_eq!(pool.len(), 1);
        for _ in 0..5 {
            pool.step_ticks(1.0);
        }
        assert!(pool.is_empty(), "bubble should pop at water surface");

        spawn_sweep(&mut pool, DVec3::new(0.0, 64.0, 0.0), 0.5, 9);
        assert_eq!(pool.len(), 1);
        for _ in 0..4 {
            pool.step_ticks(1.0);
        }
        assert!(pool.is_empty(), "sweep should expire after 4 ticks");
    }

    #[test]
    fn block_chip_sprite_prefers_up_on_quads_and_falls_back_to_multipart_variants() {
        use mcrs_minecraft_mesh_block::model_quad::ModelQuad;
        use mcrs_minecraft_mesh_block::state_variants::{StateVariants, VariantShapes};
        use mcrs_minecraft_mesh_block::variant_pick::{PartSource, VariantPick};
        use mcrs_minecraft_mesh_format::face_shade::FaceShade;
        use mcrs_minecraft_mesh_format::pass::Pass;
        use mcrs_minecraft_resource_set::resource_set::ResourceSet;

        const TINY_PNG: &[u8] = &[
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9c, 0x63, 0xf8, 0xff, 0xff, 0xff, 0x7f, 0x00, 0x09, 0xfb, 0x03, 0xfd, 0x2a, 0x86,
            0xe3, 0x8a, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ];

        let mut pack = ResourceSet::default();
        for name in ["side_tex", "top_tex", "part_tex"] {
            pack.add_file(
                &format!("minecraft/textures/block/{name}.png"),
                TINY_PNG.to_vec(),
            )
            .unwrap();
        }
        let mut registry = SpriteRegistry::default();
        let north_id = registry.intern(&pack, "minecraft:block/side_tex").unwrap();
        let up_id = registry.intern(&pack, "minecraft:block/top_tex").unwrap();
        let part_id = registry.intern(&pack, "minecraft:block/part_tex").unwrap();
        let north_sprite = registry.sprite(north_id).unwrap();
        let up_sprite = registry.sprite(up_id).unwrap();
        let part_sprite = registry.sprite(part_id).unwrap();

        let make_quad = |facing: Direction, sprite: u16, tint: Tint| ModelQuad {
            positions: [Vec3::ZERO; 4],
            uvs: [[0.0; 2]; 4],
            cull: None,
            facing,
            face: None,
            sprite,
            pass: Pass::Solid,
            shade: FaceShade::Factor(1.0),
            tint,
            emission: 0,
        };

        let grass_rgb = [0.42, 0.76, 0.24];
        let quads_only = BlockInfo {
            quads: vec![
                make_quad(Direction::North, north_id, Tint::None),
                make_quad(Direction::Up, up_id, Tint::Grass),
            ],
            ..BlockInfo::default()
        };
        let picked_default =
            block_chip_sprite_from_info(&quads_only, &registry, None, |_| grass_rgb).unwrap();
        assert_eq!(picked_default.atlas_array, up_sprite.array);
        assert_eq!(picked_default.atlas_layer, up_sprite.layer);
        assert_eq!(picked_default.tint, grass_rgb);

        let picked_north =
            block_chip_sprite_from_info(&quads_only, &registry, Some(Direction::North), |_| {
                grass_rgb
            })
            .unwrap();
        assert_eq!(picked_north.atlas_layer, north_sprite.layer);
        assert_eq!(picked_north.tint, [1.0, 1.0, 1.0]);

        let multipart = BlockInfo {
            variants: Some(Box::new(StateVariants {
                pick: VariantPick {
                    seed_offset: [0, 0, 0],
                    source: PartSource::Multipart,
                    weights: vec![vec![1], vec![1]],
                },
                shapes: VariantShapes::Parts(vec![
                    vec![vec![make_quad(Direction::East, north_id, Tint::None)]],
                    vec![vec![make_quad(Direction::Up, part_id, Tint::Foliage)]],
                ]),
            })),
            ..BlockInfo::default()
        };
        let foliage_rgb = [0.28, 0.65, 0.2];
        let picked_part =
            block_chip_sprite_from_info(&multipart, &registry, None, |_| foliage_rgb).unwrap();
        assert_eq!(picked_part.atlas_array, part_sprite.array);
        assert_eq!(picked_part.atlas_layer, part_sprite.layer);
        assert_eq!(picked_part.tint, foliage_rgb);

        let with_particle = BlockInfo {
            particle: Some((north_id, Tint::None)),
            ..quads_only
        };
        let picked_particle =
            block_chip_sprite_from_info(&with_particle, &registry, Some(Direction::Up), |_| {
                grass_rgb
            })
            .unwrap();
        assert_eq!(picked_particle.atlas_layer, north_sprite.layer);
        assert_eq!(picked_particle.tint, [1.0, 1.0, 1.0]);

        let mut hit_pool = ParticlePool::default();
        spawn_block_hit_chips(
            &mut hit_pool,
            BlockPos::new(1, 64, 1),
            Direction::North,
            picked_particle,
            99,
        );
        assert_eq!(hit_pool.len(), 1);
        let hit = hit_pool.particles()[0];
        assert!(
            hit.pos.z < 1.0,
            "north hit chip must spawn outside north face"
        );
        assert!((0.06..=0.12).contains(&hit.size), "got size {}", hit.size);
    }
}
