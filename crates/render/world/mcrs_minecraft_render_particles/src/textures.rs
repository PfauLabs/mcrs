use bevy::asset::{AssetPath, LoadState};
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::extract_resource::ExtractResource;
use mcrs_minecraft_resource_set::vanilla_source;

use crate::pool::ParticleKind;

pub const PARTICLE_TEXTURE_COUNT: usize = 25;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum ParticleTexture {
    Splash0 = 0,
    Splash1 = 1,
    Splash2 = 2,
    Splash3 = 3,
    Bubble = 4,
    Generic0 = 5,
    Generic1 = 6,
    Generic2 = 7,
    Generic3 = 8,
    Generic4 = 9,
    Generic5 = 10,
    Generic6 = 11,
    Generic7 = 12,
    CriticalHit = 13,
    EnchantedHit = 14,
    Damage = 15,
    Sweep0 = 16,
    Sweep1 = 17,
    Sweep2 = 18,
    Sweep3 = 19,
    Sweep4 = 20,
    Sweep5 = 21,
    Sweep6 = 22,
    Sweep7 = 23,
    Flame = 24,
}

impl ParticleTexture {
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[must_use]
    pub(crate) fn for_particle(kind: ParticleKind, age: f32, lifetime: f32) -> Option<Self> {
        let frac = if lifetime > 0.0 {
            (age / lifetime).clamp(0.0, 0.999)
        } else {
            0.0
        };
        match kind {
            ParticleKind::BlockChip { .. } => None,
            ParticleKind::Splash | ParticleKind::Rain => {
                let frame = (frac * 4.0) as usize;
                Some(match frame {
                    0 => Self::Splash0,
                    1 => Self::Splash1,
                    2 => Self::Splash2,
                    _ => Self::Splash3,
                })
            }
            ParticleKind::Bubble { .. } => Some(Self::Bubble),
            ParticleKind::Crit { enchanted } => Some(if enchanted {
                Self::EnchantedHit
            } else {
                Self::CriticalHit
            }),
            ParticleKind::DamageIndicator => Some(Self::Damage),
            ParticleKind::SweepAttack => {
                let frame = (frac * 8.0) as usize;
                Some(match frame {
                    0 => Self::Sweep0,
                    1 => Self::Sweep1,
                    2 => Self::Sweep2,
                    3 => Self::Sweep3,
                    4 => Self::Sweep4,
                    5 => Self::Sweep5,
                    6 => Self::Sweep6,
                    _ => Self::Sweep7,
                })
            }
            ParticleKind::Poof | ParticleKind::Smoke => {
                let frame = (frac * 8.0) as usize;
                Some(match frame {
                    0 => Self::Generic7,
                    1 => Self::Generic6,
                    2 => Self::Generic5,
                    3 => Self::Generic4,
                    4 => Self::Generic3,
                    5 => Self::Generic2,
                    6 => Self::Generic1,
                    _ => Self::Generic0,
                })
            }
            ParticleKind::Flame => Some(Self::Flame),
        }
    }
}

pub const PARTICLE_TEXTURE_PATHS: [&str; PARTICLE_TEXTURE_COUNT] = [
    "minecraft/textures/particle/splash_0.png",
    "minecraft/textures/particle/splash_1.png",
    "minecraft/textures/particle/splash_2.png",
    "minecraft/textures/particle/splash_3.png",
    "minecraft/textures/particle/bubble.png",
    "minecraft/textures/particle/generic_0.png",
    "minecraft/textures/particle/generic_1.png",
    "minecraft/textures/particle/generic_2.png",
    "minecraft/textures/particle/generic_3.png",
    "minecraft/textures/particle/generic_4.png",
    "minecraft/textures/particle/generic_5.png",
    "minecraft/textures/particle/generic_6.png",
    "minecraft/textures/particle/generic_7.png",
    "minecraft/textures/particle/critical_hit.png",
    "minecraft/textures/particle/enchanted_hit.png",
    "minecraft/textures/particle/damage.png",
    "minecraft/textures/particle/sweep_0.png",
    "minecraft/textures/particle/sweep_1.png",
    "minecraft/textures/particle/sweep_2.png",
    "minecraft/textures/particle/sweep_3.png",
    "minecraft/textures/particle/sweep_4.png",
    "minecraft/textures/particle/sweep_5.png",
    "minecraft/textures/particle/sweep_6.png",
    "minecraft/textures/particle/sweep_7.png",
    "minecraft/textures/particle/flame.png",
];

#[derive(Resource, Clone, Default, PartialEq, ExtractResource)]
#[extract_app(RenderApp)]
pub struct ParticleTextures {
    pub handles: [Option<Handle<Image>>; PARTICLE_TEXTURE_COUNT],
    pub revision: u64,
}

pub fn load_particle_textures(
    mut textures: ResMut<ParticleTextures>,
    asset_server: Res<AssetServer>,
) {
    let mut changed = false;
    for (slot, path) in textures
        .handles
        .iter_mut()
        .zip(PARTICLE_TEXTURE_PATHS.iter())
    {
        let asset_path = AssetPath::from(*path).with_source(vanilla_source::SOURCE);
        let ready = slot.as_ref().is_some_and(|existing| {
            existing.path() == Some(&asset_path)
                && matches!(
                    asset_server.load_state(existing.id()),
                    LoadState::Loaded | LoadState::Loading
                )
        });
        if !ready {
            *slot = Some(asset_server.load(asset_path));
            changed = true;
        }
    }
    if changed {
        textures.revision = textures.revision.wrapping_add(1);
    }
}
