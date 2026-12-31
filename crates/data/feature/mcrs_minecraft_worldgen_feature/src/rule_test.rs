use mcrs_minecraft_data_value::data_value;
use mcrs_minecraft_resource::ResourceLocationBuf;

use mcrs_minecraft_block_predicate::block_state::BlockState;

#[data_value(registry = crate::rule_test_type_keys::RuleTestType, key = "predicate_type")]
#[derive(Debug, Clone, PartialEq)]
pub enum RuleTest {
    AlwaysTrue,
    BlockMatch {
        block: ResourceLocationBuf,
    },
    #[data_value(BlockstateMatch)]
    BlockStateMatch {
        block_state: BlockState,
    },
    TagMatch {
        tag: ResourceLocationBuf,
    },
    HeightMatch {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        min_inclusive: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        max_inclusive: i32,
    },
    RandomBlockMatch {
        block: ResourceLocationBuf,
        probability: f32,
    },
    #[data_value(RandomBlockstateMatch)]
    RandomBlockStateMatch {
        block_state: BlockState,
        probability: f32,
    },
    AllOf {
        rules: Vec<RuleTest>,
    },
    AnyOf {
        rules: Vec<RuleTest>,
    },
    Not {
        rule: Box<RuleTest>,
    },
}
