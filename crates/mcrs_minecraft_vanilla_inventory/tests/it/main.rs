#![cfg(test)]

mod capture;
mod commands;
mod drops;
mod fixture;
mod player_file;
#[cfg(not(miri))]
mod player_item_file;
mod slot_policy;
mod swing;
