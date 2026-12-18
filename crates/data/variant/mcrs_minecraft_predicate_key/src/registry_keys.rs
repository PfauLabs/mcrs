use mcrs_minecraft_resource::{Registered, RegistryKey};

pub const CUSTOM_STAT: RegistryKey<crate::custom_stat_keys::CustomStat> =
    <crate::custom_stat_keys::CustomStat as Registered>::REGISTRY;

pub const ENTITY_SUB_PREDICATE_TYPE: RegistryKey<
    crate::entity_sub_predicate_type_keys::EntitySubPredicateType,
> = <crate::entity_sub_predicate_type_keys::EntitySubPredicateType as Registered>::REGISTRY;

pub const STAT_TYPE: RegistryKey<crate::stat_type_keys::StatType> =
    <crate::stat_type_keys::StatType as Registered>::REGISTRY;
