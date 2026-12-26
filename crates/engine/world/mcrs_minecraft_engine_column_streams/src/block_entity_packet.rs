use std::borrow::Cow;

use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_entity::{
    GeneratedBlockEntity, TrialSpawnerPhase, client_data, has_update_packet,
};
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_item_shape::{NameLookup, NoNames};
use mcrs_minecraft_item_shape_codec::list_tag_members;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt_serde::to_nbt_compound;
use mcrs_minecraft_protocol_clientbound::chunk::ChunkDataBlockEntity;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundBlockEntityData;
use mcrs_voxel::BlockStateId;

pub fn packet_entry(
    entry: &GeneratedBlockEntity,
    state: BlockStateId,
    blocks: &Blocks,
    names: Option<&impl NameLookup>,
) -> Result<ChunkDataBlockEntity<'static>, mcrs_minecraft_nbt::Error> {
    let pos = entry.position();
    Ok(ChunkDataBlockEntity {
        packed_xz: (((pos.x & 15) << 4) | (pos.z & 15)) as i8,
        y: pos.y as i16,
        kind: entry.kind(),
        data: Cow::Owned(data_for_client(entry, state, blocks, names)?),
    })
}

pub fn block_entity_update(
    entry: &GeneratedBlockEntity,
    state: BlockStateId,
    blocks: &Blocks,
) -> Result<Option<ClientboundBlockEntityData>, mcrs_minecraft_nbt::Error> {
    let kind = entry.kind();
    if !has_update_packet(kind) {
        return Ok(None);
    }
    Ok(Some(ClientboundBlockEntityData {
        pos: entry.position(),
        data: Some((
            kind,
            data_for_client(entry, state, blocks, None::<&NoNames>)?,
        )),
    }))
}

fn data_for_client(
    entry: &GeneratedBlockEntity,
    state: BlockStateId,
    blocks: &Blocks,
    names: Option<&impl NameLookup>,
) -> Result<NbtCompound, mcrs_minecraft_nbt::Error> {
    let kind = entry.kind();
    let phase = match kind {
        BlockEntityType::TrialSpawner => trial_spawner_phase(state, blocks),
        _ => TrialSpawnerPhase::Other,
    };
    let mut data = client_data(kind, to_nbt_compound(entry)?, phase);
    if let Some(names) = names {
        list_tag_members(&mut data, names);
    }
    Ok(data)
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
