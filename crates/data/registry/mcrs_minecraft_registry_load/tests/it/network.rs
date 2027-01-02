use mcrs_minecraft_registries::{ClientPacks, Declaration, Diagnostic, NetworkSnapshot};
use mcrs_minecraft_resource_id::{Namer, Resolve, ResolveError, Resolver};

use crate::support::{Damage, Packs, damage, declarations_with, report_errors, rl};

struct Refusing(Damage);

impl Resolve for Refusing {
    type Named = Damage;

    fn resolve<C: Resolver>(named: Damage, _: &C) -> Result<Self, ResolveError> {
        Ok(Refusing(named))
    }

    fn name<C: Namer + Resolver>(&self, _: &C) -> Result<Damage, ResolveError> {
        match self.0.message_id.as_str() {
            "t:huge" => Err(ResolveError::new("the value is too large")),
            _ => Ok(self.0.clone()),
        }
    }
}

impl From<&Damage> for Refusing {
    fn from(damage: &Damage) -> Self {
        Refusing(damage.clone())
    }
}

impl From<Refusing> for Damage {
    fn from(refusing: Refusing) -> Self {
        refusing.0
    }
}

fn synced_damage() -> Vec<Declaration> {
    declarations_with(
        Declaration::data::<Damage>()
            .synced_via::<Refusing>()
            .into(),
    )
}

#[test]
fn an_entry_that_cannot_be_sent_fails_the_snapshot_naming_it() {
    let packs = Packs::new().world(
        "a",
        &[
            ("data/t/damage_type/fine.json", &damage("t:fine")),
            ("data/t/damage_type/huge.json", &damage("t:huge")),
        ],
    );
    let (registries, _) = packs.load(synced_damage()).unwrap();
    let errors = report_errors(&NetworkSnapshot::new(&registries));
    assert!(
        matches!(
            &errors[..],
            [Diagnostic::Entry { registry, entry, message, .. }]
                if *registry == rl("damage_type")
                    && *entry == rl("t:huge")
                    && message.contains("too large")
        ),
        "{errors:?}"
    );
}

#[test]
fn only_synced_registries_have_registry_data() {
    let packs = || Packs::new().world("a", &[("data/t/damage_type/fine.json", &damage("t:fine"))]);
    let registry_data = |declarations: Vec<Declaration>| {
        let (registries, _) = packs().load(declarations).unwrap();
        let snapshot = NetworkSnapshot::new(&registries).unwrap();
        snapshot.registry_data(ClientPacks::Unknown).count()
    };
    assert_eq!(registry_data(synced_damage()), 1);
    assert_eq!(
        registry_data(declarations_with(Declaration::data::<Damage>().into())),
        0
    );
}
