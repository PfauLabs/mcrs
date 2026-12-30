use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::{IdNames, NameIds};
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::Prototype;
use mcrs_minecraft_item_stack::Prototypes;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocation;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SetForm {
    #[default]
    Names,
    Members,
}

pub struct RegistryNames<'a> {
    registries: &'a Registries,
    items: Option<&'a ItemTable>,
    form: SetForm,
}

impl<'a> RegistryNames<'a> {
    #[must_use]
    pub fn new(registries: &'a Registries, items: &'a ItemTable) -> Self {
        Self {
            registries,
            items: Some(items),
            form: SetForm::Names,
        }
    }

    #[must_use]
    pub fn in_form(self, form: SetForm) -> Self {
        Self { form, ..self }
    }

    pub(crate) fn without_items(registries: &'a Registries) -> Self {
        Self {
            registries,
            items: None,
            form: SetForm::Names,
        }
    }
}

impl Prototypes for RegistryNames<'_> {
    fn prototype(&self, kind: Kind) -> Option<&Prototype> {
        self.items?.prototype(kind)
    }
}

impl NameIds for RegistryNames<'_> {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        if table == NameTable::Item {
            return self.items?.id(name);
        }
        self.registries.id_of(table.registry(), name)
    }

    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.registries.tag_id_of(table.registry(), name)
    }
}

impl IdNames for RegistryNames<'_> {
    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        if table == NameTable::Item {
            return self.items?.name(id);
        }
        let names = self.registries.names_of(table.registry())?;
        Some(names.get(usize::from(id))?.as_location())
    }

    fn tag_name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        let name = self.registries.tag_name_of(table.registry(), id)?;
        Some(name.as_location())
    }

    fn lists_tags(&self) -> bool {
        self.form == SetForm::Members
    }

    fn tag_members(&self, table: NameTable, id: u16) -> Option<&[u16]> {
        let tag_only = matches!(table, NameTable::DamageType | NameTable::BannerPattern);
        if !self.lists_tags() || tag_only {
            return None;
        }
        self.registries.tag_members_of(table.registry(), id)
    }
}

#[cfg(feature = "bevy")]
#[derive(bevy_ecs::system::SystemParam)]
pub struct ListedNames<'w> {
    form: Option<bevy_ecs::system::Res<'w, SetForm>>,
    registries: Option<bevy_ecs::system::Res<'w, mcrs_minecraft_registries::CurrentRegistries>>,
    items: Option<bevy_ecs::system::Res<'w, ItemTable>>,
}

#[cfg(feature = "bevy")]
impl ListedNames<'_> {
    #[must_use]
    pub fn get(&self) -> Option<RegistryNames<'_>> {
        RegistryNames::listed(
            self.form.as_deref().copied()?,
            self.registries.as_deref()?,
            self.items.as_deref()?,
        )
    }
}

#[cfg(feature = "bevy")]
impl<'a> RegistryNames<'a> {
    #[must_use]
    pub fn listed_in(world: &'a bevy_ecs::world::World) -> Option<Self> {
        Self::listed(
            world.get_resource::<SetForm>().copied()?,
            world.get_resource::<mcrs_minecraft_registries::CurrentRegistries>()?,
            world.get_resource::<ItemTable>()?,
        )
    }

    fn listed(form: SetForm, registries: &'a Registries, items: &'a ItemTable) -> Option<Self> {
        (form == SetForm::Members).then(|| Self::new(registries, items).in_form(form))
    }
}
