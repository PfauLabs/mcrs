#![doc = include_str!("../README.md")]

mod decode;
mod encode;
mod shape;

use proc_macro::TokenStream;
use syn::{DeriveInput, parse_macro_input};

use crate::shape::Shape;

#[proc_macro_derive(Encode)]
pub fn derive_encode(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    Shape::read(input)
        .map_or_else(syn::Error::into_compile_error, |shape| {
            encode::expand(&shape)
        })
        .into()
}

#[proc_macro_derive(Decode)]
pub fn derive_decode(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    Shape::read(input)
        .and_then(|shape| decode::expand(&shape))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
