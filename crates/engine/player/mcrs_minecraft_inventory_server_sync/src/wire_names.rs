use bevy_ecs::system::Res;
use bevy_ecs::system::SystemParam;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_registries::registry_names::SetForm;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_registries::CurrentRegistries;

#[derive(SystemParam)]
pub(crate) struct WireNames<'w> {
    table: Res<'w, ItemTable>,
    registries: Res<'w, CurrentRegistries>,
    form: Option<Res<'w, SetForm>>,
}

impl WireNames<'_> {
    pub(crate) fn names(&self) -> RegistryNames<'_> {
        let form = self.form.as_deref().copied().unwrap_or_default();
        RegistryNames::new(&self.registries, &self.table).in_form(form)
    }
}
