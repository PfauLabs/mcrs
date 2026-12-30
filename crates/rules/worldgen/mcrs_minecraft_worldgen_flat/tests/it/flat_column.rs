use mcrs_minecraft_anvil::StoredColumn;
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_column::{ColumnDraft, ColumnGenerator, PlanInputs};
use mcrs_minecraft_worldgen_flat::FlatGenerator;
use mcrs_voxel::{BlockStateId, ColumnPos, LocalPos};

use crate::support::{blocks, fixture_generator, predicates};

fn generate(name: &str, layout: ColumnLayout) -> Option<StoredColumn> {
    let generator = fixture_generator("valid", "fgen", name)?;
    let inputs = PlanInputs {
        seed: WorldSeed::default(),
        layout,
        blocks: blocks(),
        registries: test_registries(),
        predicates: predicates()?,
    };
    let plan = generator.plan(&inputs).ok()?;
    let mut draft = ColumnDraft::new(layout);
    draft.begin(ColumnPos::new(3, -2), u8::MAX);
    FlatGenerator::column(&plan, ColumnPos::new(3, -2), &mut draft);
    let column = draft.finish(blocks().state_count(), inputs.predicates);
    column.ok().map(|column| *column)
}

fn state(name: &str) -> Option<BlockStateId> {
    blocks().default_state(name)
}

fn biome_id(name: &str) -> Option<u8> {
    let biomes = test_registries().registry::<BiomeFile>()?;
    let id = biomes.by_name(ResourceLocation::read(name).ok()?)?;
    id.narrow().ok()
}

fn block_at(column: &StoredColumn, min_y: i32, y: i32) -> Option<BlockStateId> {
    let offset = usize::try_from(y - min_y).ok()?;
    let section = column.sections.get(offset / 16)?;
    Some(
        section
            .blocks
            .get(LocalPos::new(0, u8::try_from(offset % 16).ok()?, 0)),
    )
}

#[test]
fn the_layer_column_starts_at_min_y_and_the_biome_fills_every_section() {
    let desert = biome_id("minecraft:desert");
    let layout = ColumnLayout::new(-4, 24).expect("the overworld extent");
    let column = generate("layers", layout).expect("layers generates");
    let wanted = [
        (-64, "minecraft:bedrock"),
        (-63, "minecraft:dirt"),
        (-62, "minecraft:dirt"),
        (-61, "minecraft:oak_planks"),
        (-60, "minecraft:air"),
        (319, "minecraft:air"),
    ];
    for (y, name) in wanted {
        assert_eq!(block_at(&column, -64, y), state(name), "{y}");
    }
    assert_eq!(column.sections.len(), 24, "each section is present");
    for section in &column.sections {
        let biomes = &section.biomes;
        assert_eq!(biomes.get_cell(3, 15, 9), desert, "above the layers");
        assert_eq!(biomes.get_cell(0, 0, 0), desert, "at the base");
    }
    assert_eq!(
        column.heightmaps.surface.0.get(5, 7),
        -60,
        "above the planks"
    );
}

#[test]
fn a_layer_column_higher_than_the_dimension_is_cut() {
    let layout = ColumnLayout::new(0, 1).expect("one section");
    let column = generate("short", layout).expect("short generates");
    assert_eq!(column.sections.len(), 1, "one section");
    assert_eq!(
        block_at(&column, 0, 15),
        state("minecraft:stone"),
        "stone at the top"
    );
}

#[test]
fn a_missing_or_unknown_biome_is_plains() {
    let layout = ColumnLayout::new(0, 1).expect("one section");
    for name in ["nobiome", "badbiome"] {
        let column = generate(name, layout).unwrap_or_else(|| panic!("{name} generates"));
        assert_eq!(
            column.sections[0].biomes.get_cell(0, 0, 0),
            biome_id("minecraft:plains"),
            "{name}"
        );
    }
}
