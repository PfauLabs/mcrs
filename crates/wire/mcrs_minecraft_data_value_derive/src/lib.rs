mod args;
mod data_value;
mod held_copy;
mod implementation;
mod registry;
mod serde_attrs;

use proc_macro::TokenStream;
use syn::{DeriveInput, Error, parse_macro_input};

#[proc_macro_attribute]
pub fn data_value(args: TokenStream, item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as DeriveInput);
    data_value::data_value(args, input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}
