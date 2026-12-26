use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_heightmap::build_column_heightmaps;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_column::{ColumnDraft, ColumnGenerator, DraftSection, PlanInputs};
use mcrs_minecraft_worldgen_flat::FlatGenerator;
use mcrs_voxel::ColumnPos;

use crate::support::{blocks, fixture_generator, fixture_settings, predicates};

fn generate(name: &str, layout: ColumnLayout) -> Option<Vec<DraftSection>> {
    let generator = FlatGenerator(fixture_generator("valid", "fgen", name)?);
    let inputs = PlanInputs {
        seed: WorldSeed::default(),
        layout,
        blocks: blocks(),
        registries: test_registries(),
    };
    let plan = generator.plan(&inputs).ok()?;
    let mut draft = ColumnDraft::new(layout);
    draft.begin(ColumnPos::new(3, -2), u8::MAX);
    FlatGenerator::column(&plan, ColumnPos::new(3, -2), &mut draft);
    draft.finish().ok().map(std::mem::take)
}

fn state(name: &str) -> Option<VoxelId> {
    Some(VoxelId(blocks().default_state(name)?.number()))
}

fn block_at(sections: &[DraftSection], min_y: i32, y: i32) -> Option<VoxelId> {
    let offset = usize::try_from(y - min_y).ok()?;
    let (blocks, _) = sections.get(offset / 16)?.as_ref()?;
    blocks.get_cell(0, offset % 16, 0)
}

#[test]
fn the_layer_column_starts_at_min_y_and_the_biome_fills_every_section() {
    let settings = fixture_settings("valid", "fgen", "layers")
        .and_then(Result::ok)
        .expect("layers decodes");
    let predicates = predicates().expect("the corpus has block tags");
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
    for section in &column {
        let (_, biomes) = section.as_ref().expect("each section is present");
        assert_eq!(
            biomes.get_cell(3, 15, 9),
            Some(settings.biome),
            "above the layers"
        );
        assert_eq!(
            biomes.get_cell(0, 0, 0),
            Some(settings.biome),
            "at the base"
        );
    }
    assert_eq!(
        build_column_heightmaps(&column, layout, predicates)
            .surface
            .0
            .get(5, 7),
        -60,
        "above the planks"
    );
}

#[test]
fn a_layer_column_higher_than_the_dimension_is_cut() {
    let layout = ColumnLayout::new(0, 1).expect("one section");
    let column = generate("short", layout).expect("short generates");
    assert_eq!(column.len(), 1, "one section");
    assert_eq!(
        block_at(&column, 0, 15),
        state("minecraft:stone"),
        "stone at the top"
    );
}
