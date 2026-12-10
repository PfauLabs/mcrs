use bevy_ecs::entity::Entity;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::SystemParam;
use bevy_ecs::world::World;
use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_component::ItemTemplate;
use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_component::Patch;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::StackWithTable;
use mcrs_minecraft_item_table::ItemTable;

#[derive(SystemParam)]
pub struct Stacks<'w, 's> {
    stacks: Query<'w, 's, (&'static Kind, &'static Count, &'static Patch)>,
    table: Res<'w, ItemTable>,
}

impl Stacks<'_, '_> {
    #[must_use]
    pub fn kind(&self, stack: Entity) -> Option<Kind> {
        let (kind, _, _) = self.stacks.get(stack).ok()?;
        Some(*kind)
    }

    #[must_use]
    pub fn count(&self, stack: Entity) -> Option<Count> {
        let (_, count, _) = self.stacks.get(stack).ok()?;
        Some(*count)
    }

    #[must_use]
    pub fn view(&self, stack: Entity) -> Option<StackWithTable<'_, ItemTable>> {
        let (kind, count, patch) = self.stacks.get(stack).ok()?;
        Some(StackWithTable::from_parts(
            *kind,
            *count,
            patch,
            &self.table,
        ))
    }

    #[must_use]
    pub fn view_in(world: &World, stack: Entity) -> Option<StackWithTable<'_, ItemTable>> {
        let kind = *world.get::<Kind>(stack)?;
        let count = *world.get::<Count>(stack)?;
        let patch = world.get::<Patch>(stack)?;
        let table = world.get_resource::<ItemTable>()?;
        Some(StackWithTable::from_parts(kind, count, patch, table))
    }

    #[must_use]
    pub fn to_value(&mut self, stack: Entity) -> Option<ItemStack> {
        let (kind, count, patch) = self.stacks.get(stack).ok()?;
        Some(value_of(*kind, *count, patch, &self.table))
    }

    #[must_use]
    pub fn value_in(world: &World, stack: Entity) -> Option<ItemStack> {
        let kind = *world.get::<Kind>(stack)?;
        let count = *world.get::<Count>(stack)?;
        let patch = world.get::<Patch>(stack)?;
        let table = world.get_resource::<ItemTable>()?;
        Some(value_of(kind, count, patch, table))
    }

    #[must_use]
    pub fn equals_value(&mut self, stack: Entity, value: &ItemStack) -> bool {
        self.stacks.get(stack).is_ok_and(|(kind, count, patch)| {
            *kind == value.kind() && *count == value.count() && **patch == *value.patch()
        })
    }

    #[must_use]
    pub fn mergeable(&self, left: Entity, right: Entity) -> bool {
        match (self.stacks.get(left), self.stacks.get(right)) {
            (Ok((left_kind, _, left_patch)), Ok((right_kind, _, right_patch))) => {
                left_kind == right_kind && left_patch == right_patch
            }
            _ => false,
        }
    }
}

fn value_of(kind: Kind, count: Count, patch: &Patch, table: &ItemTable) -> ItemStack {
    let mut template = ItemTemplate::new(kind, count);
    *template.patch_mut() = patch.clone();
    ItemStack::normalize(template, table.prototypes())
}
