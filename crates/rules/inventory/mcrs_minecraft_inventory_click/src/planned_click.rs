use mcrs_minecraft_container_click::EntryPress;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlannedClick {
    Operations,
    Press { entry: u16, press: EntryPress },
}
