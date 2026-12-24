use proc_macro2::TokenStream as Tokens;
use quote::quote;
use syn::punctuated::Punctuated;
use syn::{Attribute, Data, DeriveInput, Error, Fields, Ident, Path, Result, Token, parse_quote};

use crate::args::{Args, args};
use crate::held_copy::{held_copy, held_type};
use crate::implementation::deserialize;
use crate::registry::registry;
use crate::serde_attrs::{has, metas, text};

pub(crate) fn data_value(tokens: proc_macro::TokenStream, input: DeriveInput) -> Result<Tokens> {
    match args(tokens)? {
        Args::Registry(args) => registry(&args, input),
        Args::Serde { text } => from_serde(input, text.as_ref()),
    }
}

fn from_serde(mut input: DeriveInput, read_as_text: Option<&Ident>) -> Result<Tokens> {
    let serde = metas(&input.attrs)?;
    let tag = text(&serde, "tag")?;
    let krate = quote!(::mcrs_minecraft_data_value);
    let held = held_type(&input, None);
    let (dropped, body): (&[&str], Tokens) = match (&input.data, &tag) {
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
                quote!(#held::deserialize(#krate::HeldStruct(deserializer))),
            )
        }
        (Data::Enum(data), None) if has(&serde, "untagged") && read_as_text.is_none() => {
            let mut count = 0_u64;
            for variant in &data.variants {
                let serde = metas(&variant.attrs)?;
                count += u64::from(!has(&serde, "skip") && !has(&serde, "skip_deserializing"));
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
            let body = quote! {
                let value = <#krate::DataValue as ::serde::Deserialize>::deserialize(deserializer)?;
                (0..#count)
                    .find_map(|index| {
                        #held::deserialize(#krate::by_index(value.as_ref(), index)).ok()
                    })
                    .ok_or_else(|| <__D::Error as ::serde::de::Error>::custom(#message))
            };
            (&["untagged", "expecting"], body)
        }
        (Data::Enum(data), Some(tag)) if !has(&serde, "content") => {
            let read_text = read_as_text
                .map(|name| {
                    if !data.variants.iter().any(|variant| variant.ident == *name) {
                        return Err(Error::new_spanned(name, "no variant of this name"));
                    }
                    Ok(quote! {
                        if value.as_ref().as_str().is_some() {
                            return value.read::<_, __D::Error>().map(Self::#name);
                        }
                    })
                })
                .transpose()?;
            let body = quote! {
                let value = <#krate::DataValue as ::serde::Deserialize>::deserialize(deserializer)?;
                #read_text
                let chosen = #krate::by_tag::<__D::Error>(value, #tag)?;
                #held::deserialize(chosen).map_err(<__D::Error as ::serde::de::Error>::custom)
            };
            (&["tag"], body)
        }
        _ => {
            return Err(Error::new_spanned(
                &input.ident,
                "expected a struct with named fields, or an enum with `tag`, `untagged` or a registry",
            ));
        }
    };
    let copy = held_copy(&input, dropped, read_as_text)?;
    let implementation = deserialize(&input, &copy, None, &body)?;
    let derives = take_deserialize(&mut input.attrs)?;
    if !derives.iter().any(|path| is_named(path, "Serialize")) {
        strip_serde(&mut input);
    }
    Ok(quote! {
        #input
        #implementation
    })
}

fn is_named(path: &Path, name: &str) -> bool {
    path.segments.last().is_some_and(|last| last.ident == name)
}

fn take_deserialize(attrs: &mut Vec<Attribute>) -> Result<Vec<Path>> {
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
