use std::borrow::Cow;

use mcrs_minecraft_block::definition::{BlockStateFlags, Blocks};
use mcrs_minecraft_block_entity::{
    ModelledBlockEntity, SavedBlockEntity, TrialSpawnerPhase, has_update_packet,
};
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_item_shape::{IdNames, NameIds, NoNames};
use mcrs_minecraft_item_shape_codec::list_tag_members;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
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
        SavedBlockEntity::Kept(_) => {
            let flags = blocks.0.state(state).flags;
            if !flags.contains(BlockStateFlags::HAS_BLOCK_ENTITY) {
                return None;
            }
            (entry.kind()?, NbtCompound::new())
        }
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
    if let Some(names) = names {
        list_tag_members(&mut data, names);
    }
    data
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
