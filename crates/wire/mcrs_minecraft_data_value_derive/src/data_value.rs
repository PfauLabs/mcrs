use proc_macro2::TokenStream as Tokens;
use quote::quote;
use syn::punctuated::Punctuated;
use syn::{Attribute, Data, DeriveInput, Error, Fields, Ident, Path, Result, Token, parse_quote};

use crate::args::{Args, args};
use crate::held_copy::{HeldCopy, held_copy, held_type};
use crate::implementation::{Body, deserialize};
use crate::registry::registry;
use crate::serde_attrs::{has, metas, replace, tag_of, text};

pub(crate) fn data_value(tokens: proc_macro::TokenStream, input: DeriveInput) -> Result<Tokens> {
    match args(tokens)? {
        Args::Registry(args) => registry(&args, input),
        Args::Serde { text } => from_serde(input, text.as_ref()),
        Args::RefuseNull => refuse_null(input),
    }
}

fn from_serde(input: DeriveInput, read_as_text: Option<&Ident>) -> Result<Tokens> {
    let serde = metas(&input.attrs)?;
    let tag = text(&serde, "tag")?;
    let krate = quote!(::mcrs_minecraft_data_value);
    let held = held_type(&input, None);
    let owner = &input.ident;
    let (dropped, body): (&[&str], Body) = match (&input.data, &tag) {
        (Data::Struct(_), None) if has(&serde, "default") => {
            return Err(Error::new_spanned(
                serde.iter().find(|meta| meta.path().is_ident("default")),
                "`data_value` does not support `default` on a struct, put `default` on each field",
            ));
        }
        (Data::Struct(data), None)
            if matches!(data.fields, Fields::Named(_)) && read_as_text.is_none() =>
        {
            (
                &[],
                Body::Streamed(quote!(#held::deserialize(#krate::HeldStruct(deserializer)))),
            )
        }
        (Data::Enum(data), None) if has(&serde, "untagged") && read_as_text.is_none() => {
            let mut count = 0_u32;
            for variant in &data.variants {
                let serde = metas(&variant.attrs)?;
                count += u32::from(!has(&serde, "skip") && !has(&serde, "skip_deserializing"));
            }
            let message = text(&serde, "expecting")?.map_or_else(
                || {
                    format!(
                        "data did not match any variant of untagged enum {}",
                        input.ident
                    )
                },
                |message| message.value(),
            );
            let body = quote!(#krate::untagged(held, #count, #message));
            (&["untagged", "expecting"], Body::Held(body))
        }
        (Data::Enum(data), Some(tag)) if !has(&serde, "content") => {
            let read_text = read_as_text
                .map(|name| {
                    if !data.variants.iter().any(|variant| variant.ident == *name) {
                        return Err(Error::new_spanned(name, "no variant of this name"));
                    }
                    Ok(quote! {
                        let mut held = held;
                        if held.kind() == #krate::DataKind::String {
                            return held.read().map(#owner::#name);
                        }
                    })
                })
                .transpose()?;
            let tag = tag_of(tag);
            let body = quote! {
                #read_text
                #krate::tagged(held, #tag)
            };
            (&["tag"], Body::Held(body))
        }
        _ => {
            return Err(Error::new_spanned(
                &input.ident,
                "expected a struct with named fields, or an enum with `tag`, `untagged` or a registry",
            ));
        }
    };
    let copy = held_copy(&input, dropped, read_as_text)?;
    finish(input, &copy, &body)
}

fn finish(mut input: DeriveInput, copy: &HeldCopy, body: &Body) -> Result<Tokens> {
    let implementation = deserialize(&input, copy, None, body)?;
    let derives = take_deserialize(&mut input.attrs)?;
    if !derives.iter().any(|path| is_named(path, "Serialize")) {
        strip_serde(&mut input);
    }
    Ok(quote! {
        #input
        #implementation
    })
}

fn refuse_null(input: DeriveInput) -> Result<Tokens> {
    let krate = quote!(::mcrs_minecraft_data_value);
    let held = held_type(&input, None);
    let mut stated = input.clone();
    let name = format!("(stated) {}", input.ident);
    replace(
        &mut stated.attrs,
        &["rename"],
        [parse_quote!(rename = #name)],
    )?;
    let copy = held_copy(&stated, &[], None)?;
    if !matches!(&input.data, Data::Struct(data) if matches!(data.fields, Fields::Named(_)))
        || !copy.flattened.is_empty()
    {
        return Err(Error::new_spanned(
            &input.ident,
            "`refuse_null` expects a struct with named fields and no `flatten`",
        ));
    }
    let body = Body::NullRefused(quote!(#held::deserialize(#krate::HeldStruct(deserializer))));
    finish(input, &copy, &body)
}

fn is_named(path: &Path, name: &str) -> bool {
    path.segments.last().is_some_and(|last| last.ident == name)
}

fn take_deserialize(attrs: &mut [Attribute]) -> Result<Vec<Path>> {
    let mut all = Vec::new();
    for attr in attrs
        .iter_mut()
        .filter(|attr| attr.path().is_ident("derive"))
    {
        let paths: Vec<Path> = attr
            .parse_args_with(Punctuated::<Path, Token![,]>::parse_terminated)?
            .into_iter()
            .collect();
        let kept = paths.iter().filter(|path| !is_named(path, "Deserialize"));
        *attr = parse_quote!(#[derive(#(#kept),*)]);
        all.extend(paths);
    }
    if all.iter().any(|path| is_named(path, "Deserialize")) {
        Ok(all)
    } else {
        Err(Error::new(
            proc_macro2::Span::call_site(),
            "`data_value` stands above a derive of `Deserialize`",
        ))
    }
}

fn strip_serde(input: &mut DeriveInput) {
    let strip = |attrs: &mut Vec<Attribute>| attrs.retain(|attr| !attr.path().is_ident("serde"));
    strip(&mut input.attrs);
    match &mut input.data {
        Data::Struct(data) => (data.fields.iter_mut()).for_each(|field| strip(&mut field.attrs)),
        Data::Enum(data) => {
            for variant in &mut data.variants {
                strip(&mut variant.attrs);
                (variant.fields.iter_mut()).for_each(|field| strip(&mut field.attrs));
            }
        }
        Data::Union(_) => {}
    }
}
