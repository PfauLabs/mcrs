use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_attribute_key::{
    AttributeBases, AttributeId, AttributeModifier, ModifierOperation, UnknownAttribute,
};
use mcrs_minecraft_entity_attribute::{
    AttributeInstances, AttributeSnapshot, InstanceChange, InstanceEdit, InstanceModifier,
    ModifierKind, ReceivedInstance,
};
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf, rl};

fn receive(
    instances: &mut AttributeInstances,
    snapshot: &AttributeSnapshot<'_>,
) -> Result<InstanceChange, UnknownAttribute> {
    Ok(instances.replace(&ReceivedInstance::of(snapshot)?))
}

const BASES: AttributeBases = AttributeBases::new(&[], &[]);

fn modifier(
    id: ResourceLocation<'static>,
    amount: f64,
    operation: ModifierOperation,
) -> AttributeModifier<'static> {
    AttributeModifier {
        id,
        amount,
        operation,
    }
}

fn entry(
    attribute: Attribute,
    base: f64,
    modifiers: Vec<AttributeModifier<'static>>,
) -> AttributeSnapshot<'static> {
    AttributeSnapshot {
        attribute: attribute.into(),
        base,
        modifiers,
    }
}

fn modifier_ids(instances: &AttributeInstances, attribute: Attribute) -> Vec<String> {
    instances
        .set()
        .instance(attribute)
        .map(|instance| {
            instance
                .modifiers()
                .iter()
                .map(|modifier| modifier.id().to_string())
                .collect()
        })
        .unwrap_or_default()
}

struct ReceiveCase {
    name: &'static str,
    before: Vec<(Attribute, InstanceEdit)>,
    entry: AttributeSnapshot<'static>,
    value: Option<f64>,
    modifiers: &'static [&'static str],
    change: InstanceChange,
}

fn receive_cases() -> [ReceiveCase; 5] {
    use Attribute::*;
    use ModifierOperation::*;
    let ordered = || {
        entry(
            MovementSpeed,
            0.5,
            vec![
                modifier(rl!("test:b"), 1.0, AddMultipliedTotal),
                modifier(rl!("test:a"), 0.25, AddValue),
                modifier(rl!("test:b"), 100.0, AddValue),
            ],
        )
    };
    let put = |kind: ModifierKind| {
        InstanceEdit::Put(InstanceModifier::new(
            rl!("test:a").to_buf(),
            0.5,
            AddValue,
            kind,
        ))
    };
    [
        ReceiveCase {
            name: "order_of_the_entry_and_first_of_one_identifier",
            before: Vec::new(),
            entry: ordered(),
            value: Some(1.5),
            modifiers: &["test:b", "test:a"],
            change: InstanceChange::Changed,
        },
        ReceiveCase {
            name: "replaces_the_modifiers",
            before: vec![
                (MovementSpeed, put(ModifierKind::Transient)),
                (MovementSpeed, InstanceEdit::SetBase(1.0)),
            ],
            entry: entry(
                MovementSpeed,
                0.25,
                vec![modifier(rl!("test:c"), 0.5, AddValue)],
            ),
            value: Some(0.75),
            modifiers: &["test:c"],
            change: InstanceChange::Changed,
        },
        ReceiveCase {
            name: "the_same_transient_modifier",
            before: vec![
                (MovementSpeed, InstanceEdit::SetBase(0.25)),
                (MovementSpeed, put(ModifierKind::Transient)),
            ],
            entry: entry(
                MovementSpeed,
                0.25,
                vec![modifier(rl!("test:a"), 0.5, AddValue)],
            ),
            value: Some(0.75),
            modifiers: &["test:a"],
            change: InstanceChange::Unchanged,
        },
        ReceiveCase {
            name: "a_permanent_modifier_becomes_transient",
            before: vec![
                (MovementSpeed, InstanceEdit::SetBase(0.25)),
                (MovementSpeed, put(ModifierKind::Permanent)),
            ],
            entry: entry(
                MovementSpeed,
                0.25,
                vec![modifier(rl!("test:a"), 0.5, AddValue)],
            ),
            value: Some(0.75),
            modifiers: &["test:a"],
            change: InstanceChange::Changed,
        },
        ReceiveCase {
            name: "outside_the_set_of_the_type",
            before: Vec::new(),
            entry: entry(BlockInteractionRange, 9.0, Vec::new()),
            value: None,
            modifiers: &[],
            change: InstanceChange::Unchanged,
        },
    ]
}

#[test]
fn an_entry_replaces_the_base_and_the_modifiers_in_its_order() {
    for case in receive_cases() {
        let name = case.name;
        let mut instances = AttributeInstances::new(BASES);
        for (attribute, edit) in &case.before {
            let _ = instances.apply(*attribute, edit);
        }
        let attribute = case.entry.attribute.resolve().unwrap();
        assert_eq!(
            receive(&mut instances, &case.entry),
            Ok(case.change),
            "{name}"
        );
        assert_eq!(instances.value(attribute), case.value, "{name}");
        assert_eq!(
            modifier_ids(&instances, attribute),
            case.modifiers,
            "{name}"
        );
        assert_eq!(
            receive(&mut instances, &case.entry),
            Ok(InstanceChange::Unchanged),
            "{name} again"
        );
    }
}

#[test]
fn an_unknown_attribute_id_is_an_error_and_changes_nothing() {
    let id = AttributeId(i32::try_from(Attribute::ALL.len()).unwrap());
    let mut instances = AttributeInstances::new(BASES);
    let unknown = AttributeSnapshot {
        attribute: id,
        base: 5.0,
        modifiers: vec![modifier(rl!("test:a"), 1.0, ModifierOperation::AddValue)],
    };
    assert_eq!(receive(&mut instances, &unknown), Err(UnknownAttribute(id)));
    assert_eq!(instances, AttributeInstances::new(BASES));
}

#[test]
fn the_snapshot_of_each_instance_rebuilds_an_equal_value() {
    use ModifierOperation::*;
    let mut instances = AttributeInstances::new(BASES);
    let transient = |id: &str, amount: f64, operation: ModifierOperation| {
        InstanceEdit::Put(InstanceModifier::new(
            ResourceLocationBuf::read(id).unwrap(),
            amount,
            operation,
            ModifierKind::Transient,
        ))
    };
    for (attribute, edit) in [
        (Attribute::MaxHealth, InstanceEdit::SetBase(30.0)),
        (
            Attribute::MovementSpeed,
            transient("test:z", 0.5, AddMultipliedBase),
        ),
        (
            Attribute::MovementSpeed,
            transient("test:a", -0.25, AddValue),
        ),
        (Attribute::Armor, InstanceEdit::SetBase(-1.0)),
        (
            Attribute::Armor,
            transient("test:m", 2.0, AddMultipliedTotal),
        ),
    ] {
        let _ = instances.apply(attribute, &edit);
    }
    let mut rebuilt = AttributeInstances::new(BASES);
    for attribute in BASES.attributes() {
        let snapshot = instances.snapshot(attribute).unwrap();
        let _ = receive(&mut rebuilt, &snapshot).unwrap();
    }
    assert_eq!(rebuilt, instances);
    assert_eq!(instances.snapshot(Attribute::BlockInteractionRange), None);
}

#[test]
fn clearing_the_modifiers_keeps_the_bases_and_changes_what_lost_one() {
    let mut instances = AttributeInstances::new(BASES);
    let _ = receive(
        &mut instances,
        &entry(Attribute::MaxHealth, 30.0, Vec::new()),
    );
    let _ = receive(
        &mut instances,
        &entry(
            Attribute::Armor,
            2.0,
            vec![modifier(rl!("test:a"), 1.0, ModifierOperation::AddValue)],
        ),
    );
    assert_eq!(
        instances.clear_modifiers(Attribute::MaxHealth),
        Ok(InstanceChange::Unchanged)
    );
    assert_eq!(
        instances.clear_modifiers(Attribute::Armor),
        Ok(InstanceChange::Changed)
    );
    assert_eq!(instances.value(Attribute::MaxHealth), Some(30.0));
    assert_eq!(instances.value(Attribute::Armor), Some(2.0));
    assert_eq!(
        instances.clear_modifiers(Attribute::Armor),
        Ok(InstanceChange::Unchanged)
    );
}
