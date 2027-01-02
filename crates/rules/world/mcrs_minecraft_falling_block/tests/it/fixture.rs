use std::sync::LazyLock;

use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_falling_block::ConcretePairsFile;
use mcrs_minecraft_falling_block::ConcreteTable;
use mcrs_minecraft_falling_block::FallingBlockTable;
use mcrs_minecraft_falling_block::GravityStates;
use mcrs_minecraft_falling_block::PackConcretePairs;
pub use mcrs_minecraft_registry_fixtures::block_state as state;
use mcrs_minecraft_registry_fixtures::corpus;
use mcrs_minecraft_registry_fixtures::test_registries;

pub static DEFAULT_PAIRS: LazyLock<ConcretePairsFile> = LazyLock::new(|| {
    let path = std::fs::canonicalize("../../../..")
        .unwrap()
        .join("assets/mcrs/datapacks/mcrs")
        .join(mcrs_minecraft_falling_block::CONCRETE_PAIRS_PATH);
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
});

pub static TABLE: LazyLock<FallingBlockTable> = LazyLock::new(|| {
    let registries = test_registries();
    let concrete = ConcreteTable::load(
        &[PackConcretePairs {
            pack: "mcrs".to_owned(),
            file: DEFAULT_PAIRS.clone(),
        }],
        corpus(),
    )
    .unwrap();
    FallingBlockTable::new(
        corpus(),
        &registries.tags::<Block>().unwrap(),
        &registries.tags::<Fluid>().unwrap(),
        &concrete,
    )
});

pub static GRAVITY: LazyLock<GravityStates> =
    LazyLock::new(|| GravityStates::new(corpus(), &test_registries().tags::<Block>().unwrap()));
