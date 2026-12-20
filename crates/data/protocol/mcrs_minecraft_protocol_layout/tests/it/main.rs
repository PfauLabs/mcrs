#![cfg(test)]

use mcrs_minecraft_protocol_layout::{Layouts, layouts};

mod items;
mod translated;

fn layouts_778() -> &'static Layouts {
    layouts(778).unwrap()
}
