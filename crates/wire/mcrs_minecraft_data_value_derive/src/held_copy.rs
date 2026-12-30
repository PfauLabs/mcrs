use proc_macro2::TokenStream as Tokens;
use quote::{ToTokens, format_ident, quote};
use syn::{
    Data, DataStruct, DeriveInput, Error, Field, Fields, Ident, LitStr, Meta, Result, Type,
    parse_quote,
};

use crate::serde_attrs::{has, metas, replace};

pub(crate) struct HeldCopy {
    pub(crate) definition: Tokens,
    pub(crate) check: Option<Tokens>,
    pub(crate) flattened: Vec<Type>,
}

fn held_name(name: &Ident) -> Ident {
    format_ident!("Held{}", name)
}

pub(crate) fn held_type(input: &DeriveInput, mode: Option<&Type>) -> Tokens {
    let name = held_name(&input.ident);
    let (_, ty_generics, _) = input.generics.split_for_impl();
    if let Some(mode) = mode {
        quote!(<#name<#mode>>)
    } else {
        quote!(<#name #ty_generics>)
    }
}

fn fields_of(data: &mut Data) -> Vec<&mut Fields> {
    match data {
        Data::Struct(DataStruct { fields, .. }) => vec![fields],
        Data::Enum(data) => (data.variants.iter_mut())
            .map(|variant| &mut variant.fields)
            .collect(),
        Data::Union(_) => Vec::new(),
    }
}

fn is_option(ty: &Type) -> bool {
    matches!(ty, Type::Path(path)
        if path.path.segments.last().is_some_and(|segment| segment.ident == "Option"))
}

fn flattened_type(field: &mut Field) -> Result<Option<Type>> {
    if !has(&metas(&field.attrs)?, "flatten") {
        replace(&mut field.attrs, &[], [])?;
        return Ok(None);
    }
    if is_option(&field.ty) {
        return Err(Error::new_spanned(
            &field.ty,
            "a flattened field cannot be optional",
        ));
    }
    let name = LitStr::new(
        &format!("(flattened) {}", field.ident.to_token_stream()),
        proc_macro2::Span::call_site(),
    );
    let rename: Meta = parse_quote!(rename = #name);
    replace(&mut field.attrs, &["flatten"], [rename])?;
    Ok(Some(field.ty.clone()))
}

pub(crate) fn held_copy(
    input: &DeriveInput,
    dropped: &[&str],
    read_elsewhere: Option<&Ident>,
) -> Result<HeldCopy> {
    let mut copy = input.clone();
    let name = held_name(&input.ident);
    let deny_unknown_fields = has(&metas(&input.attrs)?, "deny_unknown_fields");
    let (impl_generics, _, where_clause) = input.generics.split_for_impl();
    let remote = input.ident.to_string();
    copy.ident = name.clone();
    copy.vis = syn::Visibility::Inherited;
    replace(&mut copy.attrs, dropped, [parse_quote!(remote = #remote)])?;
    if let Data::Enum(data) = &mut copy.data {
        for variant in &mut data.variants {
            if read_elsewhere == Some(&variant.ident) {
                let skip: Meta = parse_quote!(skip_deserializing);
                replace(&mut variant.attrs, &["untagged"], [skip])?;
            } else {
                replace(&mut variant.attrs, &[], [])?;
            }
        }
    }
    let mut flattened = Vec::new();
    let mut declaring = Vec::new();
    for fields in fields_of(&mut copy.data) {
        let mut types = Vec::new();
        for field in fields.iter_mut() {
            types.extend(flattened_type(field)?);
        }
        let last = types.len().saturating_sub(1);
        let checked = if deny_unknown_fields {
            types.len()
        } else {
            last
        };
        declaring.extend(types.iter().take(checked).cloned());
        flattened.extend(types);
    }
    let check = (!declaring.is_empty()).then(|| {
        quote! {
            const fn declares_fields<T: ::mcrs_minecraft_data_value::DeclaresFields>() {}
            const fn _check #impl_generics () #where_clause {
                #(declares_fields::<#declaring>();)*
            }
        }
    });
    Ok(HeldCopy {
        definition: quote! {
            #[derive(::serde::Deserialize)]
            #copy
        },
        check,
        flattened,
    })
}
