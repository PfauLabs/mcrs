#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Handler {
    command: u16,
    world: HandlerWorld,
}

impl Handler {
    #[must_use]
    pub fn new(command: u16, world: HandlerWorld) -> Self {
        Self { command, world }
    }

    #[must_use]
    pub fn command(&self) -> u16 {
        self.command
    }

    #[must_use]
    pub fn world(&self) -> HandlerWorld {
        self.world
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HandlerWorld {
    SourceDimension,
    Any,
}
