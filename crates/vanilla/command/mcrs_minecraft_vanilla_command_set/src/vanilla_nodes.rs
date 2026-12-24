use crate::VanillaCommands;
use bevy_app::App;
use mcrs_minecraft_command_effects::{AppNodesExt, Node, Place};

pub type VanillaNode<'r, 'b, P = (), K = Place> = Node<'r, 'b, VanillaCommands, P, K>;

pub trait VanillaNodesExt {
    #[track_caller]
    fn add_command(
        &mut self,
        name: &str,
        build: impl for<'r, 'b> FnOnce(VanillaNode<'r, 'b>),
    ) -> &mut Self;
}

impl VanillaNodesExt for App {
    #[track_caller]
    fn add_command(
        &mut self,
        name: &str,
        build: impl for<'r, 'b> FnOnce(VanillaNode<'r, 'b>),
    ) -> &mut Self {
        AppNodesExt::add_command::<VanillaCommands>(self, name, build)
    }
}
