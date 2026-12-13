use mcrs_minecraft_item_model::model_stack_ext::ModelStackExt;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Durability {
    pub damage: i32,
    pub max_damage: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Overlays {
    None,
    Stack,
    Capped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StackOverlay {
    pub count: u8,
    pub durability: Option<Durability>,
}

impl StackOverlay {
    #[must_use]
    pub fn of(view: StackWithTable<'_, ItemTable>) -> Self {
        Self {
            count: u8::try_from(view.count()).unwrap_or(u8::MAX),
            durability: view.is_damaged().then(|| Durability {
                damage: view.damage_value(),
                max_damage: view.max_damage(),
            }),
        }
    }
}
