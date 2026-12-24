mod buffered;
mod dispatch;

use proc_macro::TokenStream;
use syn::{DeriveInput, Error, parse_macro_input};

#[proc_macro_attribute]
pub fn dispatch(args: TokenStream, item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as DeriveInput);
    dispatch::dispatch(args, input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

#[proc_macro_attribute]
pub fn buffered(args: TokenStream, item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as DeriveInput);
    buffered::buffered(args, input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}
