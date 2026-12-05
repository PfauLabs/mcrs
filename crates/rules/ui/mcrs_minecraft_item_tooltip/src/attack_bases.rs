use mcrs_minecraft_entity_attribute::AttributeBases;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_attribute::attribute_keys::Attribute;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttackBases {
    pub attack_damage: f64,
    pub attack_speed: f64,
}

impl AttackBases {
    #[must_use]
    pub fn of(instances: Option<&AttributeInstances>, type_bases: Option<AttributeBases>) -> Self {
        let base = |attribute: Attribute| {
            instances
                .and_then(|instances| instances.base(attribute))
                .or_else(|| type_bases.and_then(|bases| bases.base(attribute)))
                .unwrap_or(attribute.definition().default)
        };
        Self {
            attack_damage: base(Attribute::AttackDamage),
            attack_speed: base(Attribute::AttackSpeed),
        }
    }
}
