use crate::support::{CorpusBlockStates, RegistryBiomes, block_definitions, column_sections};
use mcrs_minecraft_anvil::{Chunk, ChunkError, LIGHT_BYTES, parse_chunk_in_slot};
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::block_schema::PropertyValue;
use mcrs_minecraft_block::definition::BlockEntry;
use mcrs_minecraft_chunk::voxel_palette::BlockPalette;
use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_nbt::Tag;
use mcrs_voxel::{BlockStateId, ColumnPos};

fn text(value: &PropertyValue) -> String {
    match value {
        PropertyValue::Str(s) => s.to_string(),
        PropertyValue::Int(i) => i.to_string(),
        PropertyValue::Bool(b) => b.to_string(),
    }
}

fn state_properties(block: &BlockEntry, state: BlockStateId) -> Vec<(&str, &PropertyValue)> {
    let mut offset = state.number() - block.base_state_id.number();
    let mut values = Vec::new();
    for property in block.properties.0.iter().rev() {
        let index = offset as usize % property.values.len();
        offset /= property.values.len() as u16;
        values.push((&*property.name, &property.values[index]));
    }
    values.reverse();
    values
}

fn entry(name: &str, properties: &[(&str, String)]) -> Tag {
    let mut entry = Compound::new();
    entry.insert("id", name.to_string());
    if !properties.is_empty() {
        let mut props = Compound::new();
        for (key, value) in properties {
            props.insert(*key, value.clone());
        }
        entry.insert("properties", props);
    }
    Tag::Compound(entry)
}

fn default_entry(block: &BlockEntry) -> Tag {
    let properties: Vec<(&str, String)> = state_properties(block, block.default_state_id)
        .iter()
        .map(|(name, value)| (*name, text(value)))
        .collect();
    entry(block.identifier.as_str(), &properties)
}

fn section(y: i8, palette: Vec<Tag>) -> Tag {
    let len = palette.len();
    let mut states = Compound::new();
    states.insert("palette", palette);
    if len > 1 {
        let bits = mcrs_minecraft_chunk::PackedArray::bits_for(len).max(4);
        let bits = mcrs_minecraft_chunk::Bits::new(bits).unwrap();
        let indices: Vec<u16> = (0..4096).map(|i| (i % len) as u16).collect();
        states.insert(
            "data",
            Tag::from(
                mcrs_minecraft_chunk::PackedArray::pack_words(bits, &indices, |&i| u32::from(i))
                    .collect::<Box<[i64]>>()
                    .into_vec(),
            ),
        );
    }
    let mut section = Compound::new();
    section.insert("Y", y);
    section.insert("block_states", states);
    Tag::Compound(section)
}

fn section_with_light(y: i8, palette: Vec<Tag>, sky: u8, block: u8) -> Tag {
    let Tag::Compound(mut section) = section(y, palette) else {
        unreachable!()
    };
    section.insert(
        "SkyLight",
        Tag::ByteArray(vec![sky; LIGHT_BYTES].into_boxed_slice()),
    );
    section.insert(
        "BlockLight",
        Tag::ByteArray(vec![block; LIGHT_BYTES].into_boxed_slice()),
    );
    Tag::Compound(section)
}

fn chunk(sections: Vec<Tag>) -> Result<Chunk, ChunkError> {
    chunk_with_y_pos(Some(-4), sections)
}

fn chunk_with_y_pos(y_pos: Option<i32>, sections: Vec<Tag>) -> Result<Chunk, ChunkError> {
    let mut root = Compound::new();
    root.insert("DataVersion", mcrs_minecraft_core::VERSION.world_version);
    root.insert("xPos", 0);
    root.insert("zPos", 0);
    if let Some(y_pos) = y_pos {
        root.insert("yPos", y_pos);
    }
    root.insert("status", "minecraft:full".to_string());
    root.insert("isLightOn", true);
    root.insert("InhabitedTime", 0_i64);
    root.insert("LastUpdate", 0_i64);
    root.insert("sections", sections);
    let mut file = Vec::new();
    root.write_file(&mut file, "").unwrap();
    let bytes = file;
    parse_chunk_in_slot(
        ColumnPos::new(0, 0),
        &bytes,
        &mut CorpusBlockStates(block_definitions()),
        &mut RegistryBiomes(
            crate::support::test_registries()
                .registry::<BiomeFile>()
                .expect("the biomes are loaded"),
        ),
        |_| true,
    )
    .map(|chunk| chunk.expect("the column has a status"))
}

fn resolve(sections: Vec<(i8, Vec<Tag>)>) -> Result<Vec<u32>, ChunkError> {
    let lens: Vec<usize> = sections.iter().map(|(_, palette)| palette.len()).collect();
    let chunk = chunk(
        sections
            .into_iter()
            .map(|(y, palette)| section(y, palette))
            .collect(),
    )?;
    let mut ids = Vec::new();
    for (section, len) in chunk.sections.iter().zip(lens) {
        let blocks = section
            .block_states
            .as_ref()
            .expect("the section carries block states");
        let first = ids.len();
        blocks.for_each(|id| {
            if ids.len() < first + len {
                ids.push(u32::from(id.0));
            }
        });
    }
    Ok(ids)
}

fn every_state_of_a_stair_and_a_note_block_round_trips() {
    let definitions = block_definitions();
    for name in ["minecraft:oak_stairs", "minecraft:note_block"] {
        let block = definitions.block(name).unwrap();
        let states: Vec<BlockStateId> = (0..block.state_count)
            .filter_map(|offset| block.state_at(offset))
            .collect();
        let palette: Vec<Tag> = states
            .iter()
            .map(|&state| {
                let properties: Vec<(&str, String)> = state_properties(block, state)
                    .iter()
                    .map(|(name, value)| (*name, text(value)))
                    .collect();
                entry(name, &properties)
            })
            .collect();
        let ids = resolve(vec![(0, palette)]).unwrap();
        assert_eq!(
            ids,
            states
                .iter()
                .map(|s| u32::from(s.number()))
                .collect::<Vec<_>>(),
            "{name}"
        );
    }
}

fn the_typed_cases_resolve_to_the_ids_the_corpus_states() {
    let definitions = block_definitions();
    let cases = [
        (
            "minecraft:grass_block",
            vec![("snowy", "false")],
            vec![("snowy", PropertyValue::Bool(false))],
        ),
        (
            "minecraft:water",
            vec![("level", "3")],
            vec![("level", PropertyValue::Int(3))],
        ),
    ];

    for (name, saved, typed) in cases {
        let block = definitions.block(name).unwrap();
        let expected = typed
            .iter()
            .fold(block.default_state_id, |id, (property, value)| {
                block.with(id, property, value).unwrap()
            });
        let properties: Vec<(&str, String)> =
            saved.iter().map(|(k, v)| (*k, v.to_string())).collect();
        let ids = resolve(vec![(0, vec![entry(name, &properties)])]).unwrap();
        assert_eq!(ids, vec![u32::from(expected.number())], "{name}");
    }
}

fn a_decoded_chunk_resolves_every_section_palette() {
    let definitions = block_definitions();
    let sections = vec![
        (
            -4,
            vec![
                entry("minecraft:bedrock", &[]),
                entry("minecraft:deepslate", &[("axis", "y".into())]),
            ],
        ),
        (0, vec![entry("minecraft:stone", &[])]),
        (
            4,
            vec![
                entry("minecraft:air", &[]),
                entry("minecraft:water", &[("level", "0".into())]),
                entry(
                    "minecraft:oak_stairs",
                    &[
                        ("facing", "north".into()),
                        ("half", "bottom".into()),
                        ("shape", "straight".into()),
                        ("waterlogged", "true".into()),
                    ],
                ),
            ],
        ),
    ];
    let ids = resolve(sections).unwrap();
    assert_eq!(ids.len(), 6);
    assert_eq!(
        ids[0],
        u32::from(
            definitions
                .block("minecraft:bedrock")
                .unwrap()
                .default_state_id
                .number()
        )
    );
    assert_eq!(
        ids[2],
        u32::from(
            definitions
                .block("minecraft:stone")
                .unwrap()
                .default_state_id
                .number()
        )
    );
    assert_eq!(
        ids[3],
        u32::from(
            definitions
                .block("minecraft:air")
                .unwrap()
                .default_state_id
                .number()
        )
    );
    assert!(
        ids.iter()
            .all(|&id| (id as usize) < definitions.state_count())
    );
}

fn an_unknown_block_name_is_a_loud_error() {
    let err = resolve(vec![(0, vec![entry("minecraft:unobtainium", &[])])]).unwrap_err();
    assert!(
        matches!(&err, ChunkError::UnknownPaletteEntry { name } if name == "minecraft:unobtainium"),
        "{err}"
    );
}

fn a_value_the_block_does_not_declare_is_a_loud_error() {
    let properties = vec![
        ("facing", "up".to_string()),
        ("half", "bottom".to_string()),
        ("shape", "straight".to_string()),
        ("waterlogged", "false".to_string()),
    ];
    let err = resolve(vec![(0, vec![entry("minecraft:oak_stairs", &properties)])]).unwrap_err();
    assert!(
        matches!(&err, ChunkError::UnknownPaletteEntry { name } if name == "minecraft:oak_stairs"),
        "{err}"
    );
}

fn a_property_the_entry_leaves_out_keeps_its_default_value() {
    let corpus = block_definitions();
    let stairs = corpus
        .block("minecraft:oak_stairs")
        .expect("the corpus has stairs");
    let default = stairs.default_state_id;
    let facing_north = stairs
        .with_text(default, "facing", "north")
        .expect("stairs face north");

    let ids = resolve(vec![(
        0,
        vec![
            entry("minecraft:oak_stairs", &[]),
            entry("minecraft:oak_stairs", &[("facing", "north".to_string())]),
        ],
    )])
    .expect("a partial property set resolves");
    assert_eq!(
        ids,
        vec![
            u32::from(default.number()),
            u32::from(facing_north.number())
        ]
    );
}

fn a_saved_section_decodes_its_blocks_and_nothing_else() {
    let stone = block_definitions().block("minecraft:stone").unwrap();
    let chunk = chunk(vec![section_with_light(
        0,
        vec![default_entry(stone)],
        0xff,
        0xa5,
    )])
    .expect("the chunk decodes");

    let sections = column_sections(chunk.sections, &[0, 1]);

    let (blocks, _) = sections[0].as_ref().expect("the saved section");
    assert_eq!(
        blocks.0.get(0, 0, 0),
        Some(stone.default_state_id.number().into())
    );

    let (blocks, _) = sections[1]
        .as_ref()
        .expect("a Y the save skipped is empty, not absent");
    assert_eq!(blocks.0, BlockPalette::default().0);
}

const OVERWORLD_SECTIONS: std::ops::Range<i32> = -4..20;

fn overworld_sections_with_blocks(chunk: Chunk) -> Vec<i32> {
    let y_sections: Vec<i32> = OVERWORLD_SECTIONS.collect();
    column_sections(chunk.sections, &y_sections)
        .into_iter()
        .zip(OVERWORLD_SECTIONS)
        .filter_map(|(section, y)| {
            section
                .is_some_and(|(blocks, _)| blocks.0 != BlockPalette::default().0)
                .then_some(y)
        })
        .collect()
}

fn a_record_without_y_pos_places_a_section_without_y_at_zero() {
    let stone = block_definitions().block("minecraft:stone").unwrap();
    let Tag::Compound(mut section) = section(5, vec![default_entry(stone)]) else {
        unreachable!()
    };
    section.retain(|name, _| name != "Y");
    let chunk =
        chunk_with_y_pos(None, vec![Tag::Compound(section)]).expect("a record without yPos loads");
    assert_eq!(overworld_sections_with_blocks(chunk), [0]);
}

fn a_wrong_y_pos_moves_no_section_and_an_outside_section_gives_no_blocks() {
    let stone = block_definitions().block("minecraft:stone").unwrap();
    let chunk = chunk_with_y_pos(
        Some(7),
        vec![
            section(OVERWORLD_SECTIONS.end as i8, vec![default_entry(stone)]),
            section(2, vec![default_entry(stone)]),
        ],
    )
    .expect("a record with another yPos loads");
    assert_eq!(overworld_sections_with_blocks(chunk), [2]);
}

#[test]
fn a_saved_palette_resolves_against_the_block_definitions() {
    a_record_without_y_pos_places_a_section_without_y_at_zero();
    a_wrong_y_pos_moves_no_section_and_an_outside_section_gives_no_blocks();
    every_state_of_a_stair_and_a_note_block_round_trips();
    the_typed_cases_resolve_to_the_ids_the_corpus_states();
    a_decoded_chunk_resolves_every_section_palette();
    an_unknown_block_name_is_a_loud_error();
    a_value_the_block_does_not_declare_is_a_loud_error();
    a_property_the_entry_leaves_out_keeps_its_default_value();
    a_saved_section_decodes_its_blocks_and_nothing_else();
}

mod exhaustive {
    use super::*;

    #[test]
    fn every_block_default_state_round_trips_through_the_palette() {
        let definitions = block_definitions();
        let palette: Vec<Tag> = definitions.blocks().iter().map(default_entry).collect();
        let ids = resolve(vec![(0, palette)]).expect("every default state resolves");

        let mismatched: Vec<String> = definitions
            .blocks()
            .iter()
            .zip(&ids)
            .filter(|(block, id)| **id != u32::from(block.default_state_id.number()))
            .map(|(block, &id)| {
                format!(
                    "{} resolved to {id}, expected {}",
                    block.identifier.as_str(),
                    block.default_state_id.number()
                )
            })
            .collect();
        assert!(
            mismatched.is_empty(),
            "{} of {} blocks disagree:\n{}",
            mismatched.len(),
            ids.len(),
            mismatched.join("\n")
        );
    }
}
