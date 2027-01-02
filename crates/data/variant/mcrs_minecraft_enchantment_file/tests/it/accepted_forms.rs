use mcrs_minecraft_enchantment_file::EnchantmentEffectsFile;
use mcrs_minecraft_fixtures::fixture;
use mcrs_minecraft_nbt_serde::{from_tag, to_nbt_tag};
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_registry_fixtures::sorted;
use mcrs_minecraft_registry_fixtures::{read_named, test_registries};
use mcrs_minecraft_resource_id::Resolve;
use mcrs_minecraft_snbt::parse_tag;

#[test]
fn each_form_of_the_effects_is_read_as_the_game_reads_it() {
    let mut accepted = 0;
    let mut refused = 0;
    let mut mismatches = Vec::new();
    for line in fixture("enchantment_effect_forms").text().lines() {
        let mut parts = line.split('\t');
        match (parts.next(), parts.next(), parts.next()) {
            (Some(json), Some("accepted"), Some(written)) => {
                accepted += 1;
                if let Err(mismatch) = written_as(json, written) {
                    mismatches.push(format!("{json}: {mismatch}"));
                }
            }
            (Some(json), Some("refused"), None) => {
                refused += 1;
                if read_named::<EnchantmentEffectsFile>(test_registries(), json).is_ok() {
                    mismatches.push(format!("{json}: accepted, the game refuses it"));
                }
            }
            _ => panic!("not a recorded form: {line}"),
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    assert!(accepted > 0 && refused > 0);
}

fn written_as(json: &str, written: &str) -> Result<(), String> {
    let registries = test_registries();
    let effects: EnchantmentEffectsFile =
        read_named(registries, json).map_err(|error| error.to_string())?;
    let named = effects
        .name(registries)
        .map_err(|error| error.to_string())?;
    let tag = to_nbt_tag(&named).map_err(|error| error.to_string())?;
    let theirs = sorted(parse_tag(written).map_err(|error| error.to_string())?);
    let ours = sorted(tag.clone());
    if ours != theirs {
        return Err(format!("written as {ours:?}, the game writes {theirs:?}"));
    }
    let back: EnchantmentEffectsFile<Named> = from_tag(&tag).map_err(|error| error.to_string())?;
    let back =
        EnchantmentEffectsFile::resolve(back, registries).map_err(|error| error.to_string())?;
    if back != effects {
        return Err(format!("read back as {back:?}"));
    }
    Ok(())
}
