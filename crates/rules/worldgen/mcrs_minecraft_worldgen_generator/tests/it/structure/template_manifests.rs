use crate::fault::{Checked, Fault, OrFault};

use mcrs_minecraft_block::definition::{BlockEntry, BlockStateFlags};
use mcrs_minecraft_resource::ResourceLocationBuf;
use std::collections::{BTreeSet, HashMap};

use bytes::Buf;
use mcrs_minecraft_block_entity::Joint;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_fixtures::fixture;
use mcrs_minecraft_worldgen_feature::template::{FinalState, PaletteState};
use mcrs_minecraft_worldgen_fixtures::{dump_placements, dump_string};

use mcrs_minecraft_registry_fixtures::corpus;
use mcrs_minecraft_worldgen_feature::template::resolve_palette_state;
use mcrs_minecraft_worldgen_generator_fixtures::structures::{freeze, parse_state, resolve};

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
                    let (full, other, entity) = (r.get_u32_le(), r.get_u32_le(), r.get_u32_le());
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

fn check_manifest(dump: &DumpManifest) -> Checked {
    let id = &dump.id;
    let (template, frozen, manifest) = freeze(id);
    let frozen = frozen.palettes;
    assert_eq!(manifest.size.map(i32::from), dump.size, "{id}: size");
    assert_eq!(frozen.len(), dump.palettes.len(), "{id}: palette count");
    let file_palettes: Vec<&[PaletteState]> = match (&template.palette, &template.palettes) {
        (Some(p), None) => vec![p],
        (None, Some(ps)) => ps.iter().map(Vec::as_slice).collect(),
        _ => return Err(Fault::new("freeze accepted it")),
    };
    for (p, expected) in dump.palettes.iter().enumerate() {
        let file_palette = file_palettes
            .get(p)
            .or_fault(format!("{id}[{p}]: the file has the palette"))?;
        let mut entries = Vec::new();
        for state in *file_palette {
            entries.push(
                resolve_palette_state(corpus(), state)
                    .or_fault(format!("{id}[{p}]: a palette state resolves"))?,
            );
        }
        assert_eq!(
            entries.len(),
            expected.entries.len(),
            "{id}[{p}]: entry count"
        );
        for (i, (text, entry)) in expected.entries.iter().zip(&entries).enumerate() {
            assert_eq!(
                resolve(&parse_state(text)),
                entry.id,
                "{id}[{p}]: entry {i}"
            );
        }
        let full: HashMap<VoxelId, bool> = entries.iter().map(|e| (e.id, e.full_block)).collect();
        let blocks = frozen
            .get(p)
            .or_fault(format!("{id}[{p}]: the template has the palette"))?;
        let mut sections: Vec<u8> = Vec::new();
        for (b, nbt) in blocks.iter() {
            let is_full = *full
                .get(&b.state)
                .or_fault(format!("{id}[{p}]: a block state outside the palette"))?;
            sections.push(match (nbt.is_some(), is_full) {
                (true, _) => 2,
                (false, true) => 0,
                (false, false) => 1,
            });
        }
        assert!(sections.is_sorted(), "{id}[{p}]: sections interleave");
        let count = |section| sections.iter().filter(|&&s| s == section).count() as u32;
        assert_eq!(
            (count(0), count(1), count(2)),
            (expected.full, expected.other, expected.entity),
            "{id}[{p}]: section lengths"
        );

        let jigsaws = manifest
            .jigsaws
            .get(p)
            .or_fault(format!("{id}[{p}]: the manifest has the jigsaws"))?;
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
            let final_state = if is_structure_void(&theirs.final_state) {
                FinalState::StructureVoid
            } else {
                FinalState::State(resolve(&parse_state(&theirs.final_state)))
            };
            assert_eq!(ours.final_state, final_state, "{at}: final_state");
        }
    }
    Ok(())
}

fn has_full_default_shape(entry: &BlockEntry) -> bool {
    corpus()
        .state(entry.default_state_id)
        .flags
        .contains(BlockStateFlags::IS_COLLISION_SHAPE_FULL_BLOCK)
}

fn dynamic_full_blocks() -> Checked<BTreeSet<String>> {
    let mut dynamic = BTreeSet::new();
    for entry in corpus().blocks() {
        if !has_full_default_shape(entry) {
            continue;
        }
        let state = PaletteState {
            id: entry.identifier.clone(),
            properties: None,
        };
        let resolved = resolve_palette_state(corpus(), &state)
            .or_fault(format!("{} resolves", entry.identifier))?;
        if !resolved.full_block {
            dynamic.insert(entry.identifier.to_string());
        }
    }
    Ok(dynamic)
}

#[test]
fn reg_fld_303_a_jigsaw_with_an_invalid_orientation_reads_as_its_default_state() -> Checked {
    let resolved = |properties: &str| -> Checked<_> {
        let state: PaletteState = serde_json::from_str(&format!(
            r#"{{"id":"minecraft:jigsaw","properties":{properties}}}"#
        ))?;
        resolve_palette_state(corpus(), &state).or_fault(format!("{properties} resolves"))
    };
    let default = resolved("null")?;
    assert!(default.orientation.is_some());
    for properties in [r#"{"orientation":7}"#, r#"{"orientation":"sideways"}"#] {
        assert_eq!(resolved(properties)?, default, "{properties}");
    }
    assert_ne!(resolved(r#"{"orientation":"up_east"}"#)?, default);
    Ok(())
}

fn full_blocks_of(names: &[String]) -> Checked<BTreeSet<String>> {
    let mut full = BTreeSet::new();
    for name in names {
        let entry = corpus()
            .block(name)
            .or_fault(format!("the oracle names {name}, a block the corpus lacks"))?;
        if has_full_default_shape(entry) {
            full.insert(name.clone());
        }
    }
    Ok(full)
}

const CAT_BLACK: &str = "minecraft:village/common/animals/cat_black";

fn is_built(id: &str) -> Checked<bool> {
    Ok(mcrs_minecraft_worldgen_fixtures::is_built_template(
        &ResourceLocationBuf::read(id)?,
    ))
}

#[test]
fn built_templates_keep_the_oracle_order() -> Checked {
    let (_, manifests, _) = read_dump();
    let mut built = Vec::new();
    for manifest in &manifests {
        if manifest.id != CAT_BLACK && is_built(&manifest.id)? {
            built.push(manifest);
        }
    }
    let with_block_entities = built
        .into_iter()
        .filter(|m| m.palettes.iter().any(|p| p.entity > 0))
        .min_by(|a, b| a.id.cmp(&b.id))
        .expect("a built template carries block entity data");
    for id in [CAT_BLACK, with_block_entities.id.as_str()] {
        let dump = manifests
            .iter()
            .find(|m| m.id == id)
            .unwrap_or_else(|| panic!("{id} is not in the oracle dump"));
        check_manifest(dump)?;
    }
    Ok(())
}

mod exhaustive {
    use super::*;

    #[test]
    fn every_template_manifest_matches_the_oracle() -> Checked {
        let (dynamic, manifests, listed) = read_dump();
        assert_eq!(dynamic_full_blocks()?, full_blocks_of(&dynamic)?);
        assert_eq!(manifests.len(), 1511);
        assert_eq!(listed.len(), 33);

        for dump in &manifests {
            check_manifest(dump)?;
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
                    .blocks()
                    .iter()
                    .map(|b| (b.pos.map(i32::from), b.state))
                    .collect();
                assert_eq!(ours, expected, "{id}[{p}]: block list");
                for (i, (_, nbt)) in frozen[p].iter().enumerate() {
                    let bit = bits[i >> 3] & (1 << (i & 7)) != 0;
                    assert_eq!(nbt.is_some(), bit, "{id}[{p}] block {i}: nbt");
                }
            }
        }
        Ok(())
    }
}
