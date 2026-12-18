use mcrs_minecraft_resource::{Registered, RegistryKey, ResourceLocation, rl};

pub const POS_RULE_TEST: RegistryKey<crate::pos_rule_test_keys::PosRuleTestType> =
    <crate::pos_rule_test_keys::PosRuleTestType as Registered>::REGISTRY;

pub const RULE_BLOCK_ENTITY_MODIFIER: RegistryKey<
    crate::rule_block_entity_modifier_keys::RuleBlockEntityModifierType,
> = <crate::rule_block_entity_modifier_keys::RuleBlockEntityModifierType as Registered>::REGISTRY;

pub const RULE_TEST_TYPE: RegistryKey<crate::rule_test_type_keys::RuleTestType> =
    <crate::rule_test_type_keys::RuleTestType as Registered>::REGISTRY;

pub enum Feature {}

pub const FEATURE: RegistryKey<crate::registry_keys::Feature> =
    <crate::registry_keys::Feature as Registered>::REGISTRY;
impl Registered for crate::registry_keys::Feature {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/feature"));
}

pub const FEATURE_SIZE_TYPE: RegistryKey<crate::feature_size_type_keys::FeatureSizeType> =
    <crate::feature_size_type_keys::FeatureSizeType as Registered>::REGISTRY;

pub const FEATURE_TYPE: RegistryKey<crate::feature_type_keys::FeatureType> =
    <crate::feature_type_keys::FeatureType as Registered>::REGISTRY;

pub const FOLIAGE_PLACER_TYPE: RegistryKey<crate::foliage_placer_type_keys::FoliagePlacerType> =
    <crate::foliage_placer_type_keys::FoliagePlacerType as Registered>::REGISTRY;

pub const PLACEMENT_MODIFIER_TYPE: RegistryKey<
    crate::placement_modifier_type_keys::PlacementModifierType,
> = <crate::placement_modifier_type_keys::PlacementModifierType as Registered>::REGISTRY;

pub enum ProcessorList {}

pub const PROCESSOR_LIST: RegistryKey<crate::registry_keys::ProcessorList> =
    <crate::registry_keys::ProcessorList as Registered>::REGISTRY;
impl Registered for crate::registry_keys::ProcessorList {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/processor_list"));
}

pub const ROOT_PLACER_TYPE: RegistryKey<crate::root_placer_type_keys::RootPlacerType> =
    <crate::root_placer_type_keys::RootPlacerType as Registered>::REGISTRY;

pub const STRUCTURE_POOL_ELEMENT: RegistryKey<
    crate::structure_pool_element_keys::StructurePoolElementType,
> = <crate::structure_pool_element_keys::StructurePoolElementType as Registered>::REGISTRY;

pub const STRUCTURE_PROCESSOR: RegistryKey<
    crate::structure_processor_keys::StructureProcessorType,
> = <crate::structure_processor_keys::StructureProcessorType as Registered>::REGISTRY;

pub enum TemplatePool {}

pub const TEMPLATE_POOL: RegistryKey<crate::registry_keys::TemplatePool> =
    <crate::registry_keys::TemplatePool as Registered>::REGISTRY;
impl Registered for crate::registry_keys::TemplatePool {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/template_pool"));
}

pub const TREE_DECORATOR_TYPE: RegistryKey<crate::tree_decorator_type_keys::TreeDecoratorType> =
    <crate::tree_decorator_type_keys::TreeDecoratorType as Registered>::REGISTRY;

pub const TRUNK_PLACER_TYPE: RegistryKey<crate::trunk_placer_type_keys::TrunkPlacerType> =
    <crate::trunk_placer_type_keys::TrunkPlacerType as Registered>::REGISTRY;

pub const STATIC_REGISTRIES: &[(ResourceLocation<'static>, &[ResourceLocation<'static>])] = &[
    (
        RULE_TEST_TYPE.location(),
        crate::rule_test_type_keys::RuleTestType::ENTRIES,
    ),
    (
        RULE_BLOCK_ENTITY_MODIFIER.location(),
        crate::rule_block_entity_modifier_keys::RuleBlockEntityModifierType::ENTRIES,
    ),
    (
        POS_RULE_TEST.location(),
        crate::pos_rule_test_keys::PosRuleTestType::ENTRIES,
    ),
    (
        FEATURE_TYPE.location(),
        crate::feature_type_keys::FeatureType::ENTRIES,
    ),
    (
        PLACEMENT_MODIFIER_TYPE.location(),
        crate::placement_modifier_type_keys::PlacementModifierType::ENTRIES,
    ),
    (
        FOLIAGE_PLACER_TYPE.location(),
        crate::foliage_placer_type_keys::FoliagePlacerType::ENTRIES,
    ),
    (
        TRUNK_PLACER_TYPE.location(),
        crate::trunk_placer_type_keys::TrunkPlacerType::ENTRIES,
    ),
    (
        ROOT_PLACER_TYPE.location(),
        crate::root_placer_type_keys::RootPlacerType::ENTRIES,
    ),
    (
        TREE_DECORATOR_TYPE.location(),
        crate::tree_decorator_type_keys::TreeDecoratorType::ENTRIES,
    ),
    (
        FEATURE_SIZE_TYPE.location(),
        crate::feature_size_type_keys::FeatureSizeType::ENTRIES,
    ),
    (
        STRUCTURE_PROCESSOR.location(),
        crate::structure_processor_keys::StructureProcessorType::ENTRIES,
    ),
    (
        STRUCTURE_POOL_ELEMENT.location(),
        crate::structure_pool_element_keys::StructurePoolElementType::ENTRIES,
    ),
];
