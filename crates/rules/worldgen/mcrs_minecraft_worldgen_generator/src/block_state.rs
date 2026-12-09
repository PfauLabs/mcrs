use mcrs_minecraft_block::definition::{BlockDefinitions, BlockStateFlags};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_predicate::block_state::BlockState as ProtoBlockState;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_worldgen_feature::template::{PaletteState, ResolvedState};
use mcrs_voxel::BlockStateId;

pub(crate) fn state_of(blocks: &BlockDefinitions, voxel: VoxelId) -> Option<BlockStateId> {
    BlockStateId::checked(voxel.0, blocks.state_count())
}

pub fn try_resolve_state(
    blocks: &BlockDefinitions,
    state: &ProtoBlockState,
) -> Option<BlockStateId> {
    let block = blocks.block(state.name.as_str())?;
    let mut id = block.default_state_id;
    for (property, value) in state.properties.iter().flatten() {
        id = block.with_text(id, property, value)?;
    }
    Some(id)
}

pub(crate) const DYNAMIC_SHAPE_BLOCKS: &[&str] = &[
    Block::MovingPiston.as_static_str(),
    Block::ShulkerBox.as_static_str(),
    Block::WhiteShulkerBox.as_static_str(),
    Block::OrangeShulkerBox.as_static_str(),
    Block::MagentaShulkerBox.as_static_str(),
    Block::LightBlueShulkerBox.as_static_str(),
    Block::YellowShulkerBox.as_static_str(),
    Block::LimeShulkerBox.as_static_str(),
    Block::PinkShulkerBox.as_static_str(),
    Block::GrayShulkerBox.as_static_str(),
    Block::LightGrayShulkerBox.as_static_str(),
    Block::CyanShulkerBox.as_static_str(),
    Block::PurpleShulkerBox.as_static_str(),
    Block::BlueShulkerBox.as_static_str(),
    Block::BrownShulkerBox.as_static_str(),
    Block::GreenShulkerBox.as_static_str(),
    Block::RedShulkerBox.as_static_str(),
    Block::BlackShulkerBox.as_static_str(),
    Block::Bamboo.as_static_str(),
    Block::Scaffolding.as_static_str(),
    Block::PowderSnow.as_static_str(),
    Block::Icicle.as_static_str(),
    Block::PointedDripstone.as_static_str(),
    Block::SulfurSpike.as_static_str(),
];

pub fn resolve_palette_state(
    blocks: &BlockDefinitions,
    state: &PaletteState,
) -> Option<ResolvedState> {
    let proto = ProtoBlockState {
        name: state.id.clone(),
        properties: state.properties.clone(),
    };
    let id = try_resolve_state(blocks, &proto)?;
    let full_block = blocks
        .state(id)
        .flags
        .contains(BlockStateFlags::IS_COLLISION_SHAPE_FULL_BLOCK)
        && !DYNAMIC_SHAPE_BLOCKS.contains(&state.id.as_str());
    Some(ResolvedState {
        id: VoxelId(id.number()),
        full_block,
    })
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_resource::ResourceLocationBuf;
    use std::collections::HashMap;

    use bytes::Buf;
    use mcrs_minecraft_block_entity::Joint;
    use mcrs_minecraft_chunk::VoxelId;
    use mcrs_minecraft_fixtures::fixture;
    use mcrs_minecraft_worldgen_feature::template::PaletteState;
    use mcrs_minecraft_worldgen_fixtures::{dump_placements, dump_string};

    use crate::block_state::{DYNAMIC_SHAPE_BLOCKS, resolve_palette_state};
    use mcrs_minecraft_worldgen_generator_fixtures::structures::{freeze, parse_state, resolve};
    use mcrs_minecraft_worldgen_generator_fixtures::support::corpus;

    const MAGIC: &[u8; 8] = b"MCTMPLT0";

    struct DumpJigsaw {
        pos: [i32; 3],
        front: String,
        top: String,
        joint: String,
        name: String,
        pool: String,
        target: String,
        placement: i32,
        selection: i32,
        final_state: String,
    }

    struct DumpPalette {
        full: u32,
        other: u32,
        entity: u32,
        entries: Vec<String>,
        jigsaws: Vec<DumpJigsaw>,
    }

    struct DumpManifest {
        id: String,
        size: [i32; 3],
        palettes: Vec<DumpPalette>,
    }

    type PlacedStates = Vec<([i32; 3], String)>;

    struct DumpListed {
        id: String,
        palettes: Vec<(PlacedStates, Vec<u8>)>,
    }

    fn read_dump() -> (Vec<String>, Vec<DumpManifest>, Vec<DumpListed>) {
        let source = fixture("templates");
        let mut r = bytes::Bytes::from(source.dump(MAGIC));
        let dynamic = (0..r.get_u32_le()).map(|_| dump_string(&mut r)).collect();
        let manifests = (0..r.get_u32_le())
            .map(|_| DumpManifest {
                id: dump_string(&mut r),
                size: [r.get_i32_le(), r.get_i32_le(), r.get_i32_le()],
                palettes: (0..r.get_u32_le())
                    .map(|_| {
                        let (full, other, entity) =
                            (r.get_u32_le(), r.get_u32_le(), r.get_u32_le());
                        let entries = (0..r.get_u32_le()).map(|_| dump_string(&mut r)).collect();
                        let jigsaws = (0..r.get_u32_le())
                            .map(|_| {
                                let pos = [r.get_i32_le(), r.get_i32_le(), r.get_i32_le()];
                                let _state = dump_string(&mut r);
                                DumpJigsaw {
                                    pos,
                                    front: dump_string(&mut r),
                                    top: dump_string(&mut r),
                                    joint: dump_string(&mut r),
                                    name: dump_string(&mut r),
                                    pool: dump_string(&mut r),
                                    target: dump_string(&mut r),
                                    placement: r.get_i32_le(),
                                    selection: r.get_i32_le(),
                                    final_state: {
                                        let _raw = dump_string(&mut r);
                                        dump_string(&mut r)
                                    },
                                }
                            })
                            .collect();
                        DumpPalette {
                            full,
                            other,
                            entity,
                            entries,
                            jigsaws,
                        }
                    })
                    .collect(),
            })
            .collect();
        let listed = (0..r.get_u32_le())
            .map(|_| DumpListed {
                id: dump_string(&mut r),
                palettes: (0..r.get_u32_le())
                    .map(|_| {
                        let blocks = dump_placements(&mut r);
                        let bits = r.copy_to_bytes(blocks.len().div_ceil(8)).to_vec();
                        (blocks, bits)
                    })
                    .collect(),
            })
            .collect();
        assert!(!r.has_remaining(), "trailing bytes in {}", source.name());
        (dynamic, manifests, listed)
    }

    fn is_structure_void(state: &str) -> bool {
        state.split('[').next() == Some("minecraft:structure_void")
    }

    fn check_manifest(dump: &DumpManifest) {
        let id = &dump.id;
        let (template, frozen, manifest) = freeze(id);
        let frozen = frozen.palettes;
        assert_eq!(manifest.size.map(i32::from), dump.size, "{id}: size");
        assert_eq!(frozen.len(), dump.palettes.len(), "{id}: palette count");
        let file_palettes: Vec<&[PaletteState]> = match (&template.palette, &template.palettes) {
            (Some(p), None) => vec![p],
            (None, Some(ps)) => ps.iter().map(Vec::as_slice).collect(),
            _ => panic!("freeze accepted it"),
        };
        for (p, expected) in dump.palettes.iter().enumerate() {
            let entries: Vec<_> = file_palettes[p]
                .iter()
                .map(|state| resolve_palette_state(corpus(), state).unwrap())
                .collect();
            assert_eq!(
                entries.len(),
                expected.entries.len(),
                "{id}[{p}]: entry count"
            );
            for (i, text) in expected.entries.iter().enumerate() {
                assert_eq!(
                    resolve(&parse_state(text)),
                    entries[i].id,
                    "{id}[{p}]: entry {i}"
                );
            }
            let full: HashMap<VoxelId, bool> =
                entries.iter().map(|e| (e.id, e.full_block)).collect();
            let sections: Vec<u8> = frozen[p]
                .iter()
                .map(|b| match (b.nbt.is_some(), full[&b.state]) {
                    (true, _) => 2,
                    (false, true) => 0,
                    (false, false) => 1,
                })
                .collect();
            assert!(sections.is_sorted(), "{id}[{p}]: sections interleave");
            let count = |section| sections.iter().filter(|&&s| s == section).count() as u32;
            assert_eq!(
                (count(0), count(1), count(2)),
                (expected.full, expected.other, expected.entity),
                "{id}[{p}]: section lengths"
            );

            let jigsaws = &manifest.jigsaws[p];
            assert_eq!(
                jigsaws.len(),
                expected.jigsaws.len(),
                "{id}[{p}]: jigsaw count"
            );
            for (j, (ours, theirs)) in jigsaws.iter().zip(&expected.jigsaws).enumerate() {
                let at = format!("{id}[{p}] jigsaw {j}");
                assert_eq!(ours.pos.map(i32::from), theirs.pos, "{at}: pos");
                assert_eq!(ours.front.name(), theirs.front, "{at}: front");
                assert_eq!(ours.top.name(), theirs.top, "{at}: top");
                let joint = match ours.joint {
                    Joint::Rollable => "rollable",
                    Joint::Aligned => "aligned",
                };
                assert_eq!(joint, theirs.joint, "{at}: joint");
                assert_eq!(ours.name.to_string(), theirs.name, "{at}: name");
                assert_eq!(ours.pool.to_string(), theirs.pool, "{at}: pool");
                assert_eq!(ours.target.to_string(), theirs.target, "{at}: target");
                assert_eq!(
                    ours.placement_priority, theirs.placement,
                    "{at}: placement_priority"
                );
                assert_eq!(
                    ours.selection_priority, theirs.selection,
                    "{at}: selection_priority"
                );
                assert!(
                    !theirs.final_state.is_empty(),
                    "{at}: vanilla failed to parse final_state"
                );
                let final_state = (!is_structure_void(&theirs.final_state))
                    .then(|| resolve(&parse_state(&theirs.final_state)));
                assert_eq!(ours.final_state, final_state, "{at}: final_state");
            }
        }
    }

    const CAT_BLACK: &str = "minecraft:village/common/animals/cat_black";

    fn is_built(id: &str) -> bool {
        mcrs_minecraft_worldgen_fixtures::is_built_template(&ResourceLocationBuf::read(id).unwrap())
    }

    #[test]
    fn built_templates_keep_the_oracle_order() {
        let (_, manifests, _) = read_dump();
        let with_block_entities = manifests
            .iter()
            .filter(|m| m.id != CAT_BLACK && is_built(&m.id))
            .filter(|m| m.palettes.iter().any(|p| p.entity > 0))
            .min_by(|a, b| a.id.cmp(&b.id))
            .expect("a built template carries block entity data");
        for id in [CAT_BLACK, with_block_entities.id.as_str()] {
            let dump = manifests
                .iter()
                .find(|m| m.id == id)
                .unwrap_or_else(|| panic!("{id} is not in the oracle dump"));
            check_manifest(dump);
        }
    }

    mod exhaustive {
        use super::*;

        #[test]
        fn every_template_manifest_matches_the_oracle() {
            let (dynamic, manifests, listed) = read_dump();
            assert_eq!(dynamic, DYNAMIC_SHAPE_BLOCKS);
            assert_eq!(manifests.len(), 1511);
            assert_eq!(listed.len(), 33);

            for dump in &manifests {
                check_manifest(dump);
            }

            let mut states: HashMap<String, VoxelId> = HashMap::new();
            for dump in &listed {
                let id = &dump.id;
                let (_, frozen, _) = freeze(id);
                let frozen = frozen.palettes;
                assert_eq!(frozen.len(), dump.palettes.len(), "{id}: palette count");
                for (p, (blocks, bits)) in dump.palettes.iter().enumerate() {
                    let expected: Vec<([i32; 3], VoxelId)> = blocks
                        .iter()
                        .map(|(pos, text)| {
                            let state = *states
                                .entry(text.clone())
                                .or_insert_with(|| resolve(&parse_state(text)));
                            (*pos, state)
                        })
                        .collect();
                    let ours: Vec<([i32; 3], VoxelId)> = frozen[p]
                        .iter()
                        .map(|b| (b.pos.map(i32::from), b.state))
                        .collect();
                    assert_eq!(ours, expected, "{id}[{p}]: block list");
                    for (i, block) in frozen[p].iter().enumerate() {
                        let bit = bits[i >> 3] & (1 << (i & 7)) != 0;
                        assert_eq!(block.nbt.is_some(), bit, "{id}[{p}] block {i}: nbt");
                    }
                }
            }
        }
    }
}
