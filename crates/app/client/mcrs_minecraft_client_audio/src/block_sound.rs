use mcrs_minecraft_block::definition::{BlockDefinitions, BlockStateFlags};
use mcrs_minecraft_registries::{CurrentRegistries, Ref, Resolved};
use mcrs_minecraft_sound::{BlockSoundSet, Sound};
use mcrs_minecraft_sound_key::registry_keys::SOUND_EVENT;
use mcrs_voxel::BlockStateId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockSoundKind {
    Break,
    Step,
    Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedBlockSound {
    pub event: String,
    pub volume: f32,
    pub pitch: f32,
}

#[must_use]
pub fn resolve_block_sound(
    blocks: &BlockDefinitions,
    registries: Option<&CurrentRegistries>,
    state_id: BlockStateId,
    kind: BlockSoundKind,
) -> Option<ResolvedBlockSound> {
    let state = blocks.state(state_id);
    if state.flags.contains(BlockStateFlags::IS_AIR) {
        return None;
    }
    let set_key = state.sound_set.and_then(|id| blocks.sound_set(id));
    if let (Some(key), Some(registries)) = (set_key, registries)
        && let Some(sound_sets) = registries.registry::<BlockSoundSet>()
        && let Some(set_id) = sound_sets.by_name(key.location())
        && let Some(sound_set) = sound_sets.get(set_id)
    {
        let sound_ref = match kind {
            BlockSoundKind::Break => sound_set.break_sound.as_ref(),
            BlockSoundKind::Step => sound_set.step_sound.as_ref(),
            BlockSoundKind::Place => sound_set.place_sound.as_ref(),
        };
        if let Some(event) = sound_ref.and_then(|sound| sound_name(registries, sound)) {
            return Some(ResolvedBlockSound {
                event,
                volume: sound_set.volume,
                pitch: sound_set.pitch,
            });
        }
    }
    let material = set_key.map_or("stone", |key| material_for_sound_set(key.location().path()));
    let suffix = match kind {
        BlockSoundKind::Break => "break",
        BlockSoundKind::Step => "step",
        BlockSoundKind::Place => "place",
    };
    Some(ResolvedBlockSound {
        event: format!("minecraft:block.{material}.{suffix}"),
        volume: 1.0,
        pitch: 1.0,
    })
}

fn sound_name(registries: &CurrentRegistries, sound: &Sound<Resolved>) -> Option<String> {
    match sound {
        Ref::Id(id) => registries
            .names_of(SOUND_EVENT.location())?
            .get(usize::from(id.number()))
            .map(|name| name.as_str().to_owned()),
        Ref::Inline(value) => Some(value.sound_id.as_str().to_owned()),
    }
}

fn material_for_sound_set(path: &str) -> &'static str {
    if path.contains("grass")
        || path.contains("moss")
        || path.contains("leaves")
        || path.contains("crop")
        || path.contains("vine")
        || path.contains("foliage")
    {
        "grass"
    } else if path.contains("wood")
        || path.contains("plank")
        || path.contains("bamboo")
        || path.contains("stem")
    {
        "wood"
    } else if path.contains("sand") {
        "sand"
    } else if path.contains("gravel") || path.contains("dirt") || path.contains("mud") {
        "gravel"
    } else if path.contains("snow") || path.contains("powder_snow") {
        "snow"
    } else if path.contains("metal")
        || path.contains("copper")
        || path.contains("iron")
        || path.contains("anvil")
        || path.contains("chain")
    {
        "metal"
    } else if path.contains("glass") || path.contains("ice") || path.contains("amethyst") {
        "glass"
    } else if path.contains("wool") || path.contains("carpet") {
        "wool"
    } else {
        "stone"
    }
}
