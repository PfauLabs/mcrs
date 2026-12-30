use std::borrow::Cow;

use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_entity::{
    ModelledBlockEntity, SavedBlockEntity, TrialSpawnerPhase, has_update_packet,
};
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_item_shape::{IdNames, NameIds, NoNames};
use mcrs_minecraft_item_shape_codec::list_tag_members;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_clientbound::chunk::ChunkDataBlockEntity;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundBlockEntityData;
use mcrs_voxel::BlockStateId;

pub fn packet_entry(
    entry: &SavedBlockEntity,
    state: BlockStateId,
    blocks: &Blocks,
    names: Option<&(impl NameIds + IdNames)>,
) -> Option<ChunkDataBlockEntity<'static>> {
    let pos = entry.position()?;
    let (kind, data) = match entry {
        SavedBlockEntity::Modelled(entry) => {
            let kind = entry.kind();
            (kind, data_for_client(entry, kind, state, blocks, names))
        }
        SavedBlockEntity::Kept(_) => (blocks.0.state(state).block_entity?, NbtCompound::new()),
    };
    Some(ChunkDataBlockEntity {
        packed_xz: (((pos.x & 15) << 4) | (pos.z & 15)) as i8,
        y: pos.y as i16,
        kind,
        data: Cow::Owned(data),
    })
}

pub fn block_entity_update(
    entry: &SavedBlockEntity,
    state: BlockStateId,
    blocks: &Blocks,
) -> Option<ClientboundBlockEntityData> {
    let entry = entry.modelled()?;
    let pos = entry.position()?;
    let kind = Some(entry.kind()).filter(|kind| has_update_packet(*kind))?;
    Some(ClientboundBlockEntityData {
        pos,
        data: Some((
            kind,
            data_for_client(entry, kind, state, blocks, None::<&NoNames>),
        )),
    })
}

fn data_for_client(
    entry: &ModelledBlockEntity,
    kind: BlockEntityType,
    state: BlockStateId,
    blocks: &Blocks,
    names: Option<&(impl NameIds + IdNames)>,
) -> NbtCompound {
    let phase = match kind {
        BlockEntityType::TrialSpawner => trial_spawner_phase(state, blocks),
        _ => TrialSpawnerPhase::Other,
    };
    let mut data = entry.client_data(phase);
    if kind == BlockEntityType::Piston {
        let state = client_block_state(entry.saved().get("blockState"), blocks);
        data.put("blockState", state);
    }
    if let Some(names) = names {
        list_tag_members(&mut data, names);
    }
    data
}

fn client_block_state(saved: Option<&NbtTag>, blocks: &Blocks) -> NbtTag {
    let (name, properties) = match saved {
        Some(NbtTag::String(name)) => (Some(name.as_str()), None),
        Some(NbtTag::Compound(state)) => (state.get_string("id"), state.get_compound("properties")),
        _ => (None, None),
    };
    let Some(block) = name.and_then(|name| blocks.block(name)) else {
        return NbtTag::from(Block::Air.as_static_str());
    };
    let state = properties
        .into_iter()
        .flat_map(|properties| &properties.child_tags)
        .fold(block.default_state_id, |state, (property, value)| {
            let NbtTag::String(value) = value else {
                return state;
            };
            block.with_text(state, property, value).unwrap_or(state)
        });
    let id = NbtTag::from(block.identifier.as_str());
    let Some((_, properties)) = blocks
        .properties_of(state.number())
        .filter(|(_, properties)| !properties.is_empty())
    else {
        return id;
    };
    let mut stated = NbtCompound::new();
    let mut values = NbtCompound::new();
    for (property, value) in properties {
        values.put_string(&property, value);
    }
    stated.put("id", id);
    stated.put_component("properties", values);
    NbtTag::Compound(stated)
}

fn trial_spawner_phase(state: BlockStateId, blocks: &Blocks) -> TrialSpawnerPhase {
    let active = blocks
        .0
        .owner(state)
        .and_then(|block| block.value_of(state, "trial_spawner_state"))
        .is_some_and(|value| value.renders_to("active"));
    if active {
        TrialSpawnerPhase::Active
    } else {
        TrialSpawnerPhase::Other
    }
}
