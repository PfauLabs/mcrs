use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_registries::{Declaration, Diagnostics, Registries};
use mcrs_minecraft_registry_fixtures::corpus_biomes;
use mcrs_minecraft_registry_fixtures::{registries_declaring, test_registries};
use mcrs_minecraft_resource::Registered;
use mcrs_minecraft_worldgen_terrain::FillIds;
use mcrs_minecraft_worldgen_terrain::SurfaceIds;

use crate::fault::Checked;
use crate::fault::OrFault;

fn biomes_without(skipped: &str) -> Checked<Registries> {
    let biomes = corpus_biomes().or_fault("the corpus biomes")?;
    let names = biomes
        .iter()
        .map(|(_, name, _)| name)
        .filter(|name| name.as_str() != skipped)
        .cloned()
        .collect();
    Ok(registries_declaring(vec![Declaration::fixed(
        mcrs_minecraft_worldgen_key::registry_keys::BIOME
            .location()
            .into(),
        names,
    )]))
}

#[test]
fn the_corpus_holds_every_name_the_generator_resolves() {
    let registries = test_registries();
    let mut diagnostics = Diagnostics::default();
    assert!(
        SurfaceIds::resolve(registries, &mut diagnostics).is_some(),
        "{diagnostics}"
    );
    assert!(
        FillIds::resolve(registries, &mut diagnostics).is_some(),
        "{diagnostics}"
    );
    assert!(diagnostics.is_empty(), "{diagnostics}");
}

#[test]
fn a_biome_the_surface_names_and_the_registry_lacks_is_the_only_line_reported() -> Checked {
    let registries = biomes_without("minecraft:eroded_badlands")?;
    let mut diagnostics = Diagnostics::default();
    assert!(SurfaceIds::resolve(&registries, &mut diagnostics).is_none());
    let text = diagnostics.to_string();
    assert_eq!(text.lines().count(), 1, "{text}");
    assert!(text.contains("minecraft:worldgen/biome"), "{text}");
    assert!(text.contains("minecraft:eroded_badlands"), "{text}");
    Ok(())
}

#[test]
fn a_block_tag_the_packs_leave_out_is_empty_rather_than_an_error() {
    let blocks = Block::ENTRIES.iter().map(|&name| name.into()).collect();
    let registries = registries_declaring(vec![
        Declaration::fixed(Block::REGISTRY.location().into(), blocks),
        Declaration::fixed(
            mcrs_minecraft_worldgen_key::registry_keys::BIOME
                .location()
                .into(),
            corpus_biomes()
                .unwrap()
                .iter()
                .map(|(_, name, _)| name.clone())
                .collect(),
        ),
    ]);
    let mut diagnostics = Diagnostics::default();
    let ids = FillIds::resolve(&registries, &mut diagnostics);
    assert!(diagnostics.is_empty(), "{diagnostics}");
    assert_eq!(ids.map(|ids| ids.uncarvable), Some(None));
}
