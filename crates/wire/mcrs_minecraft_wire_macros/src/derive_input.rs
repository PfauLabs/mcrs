use proc_macro2::TokenStream;
use quote::ToTokens;
use syn::{Attribute, Data, Fields, Generics, LitInt, Result, Variant, parse_quote};

pub(crate) fn pair_variants_with_discriminants(
    variants: impl IntoIterator<Item = Variant>,
) -> Result<Vec<(i32, Variant)>> {
    let mut discriminant = 0;
    variants
        .into_iter()
        .map(|v| {
            if let Some(i) = parse_tag_attr(&v.attrs)? {
                discriminant = i;
            }

            let pair = (discriminant, v);
            discriminant += 1;
            Ok(pair)
        })
        .collect::<Result<_>>()
}

fn parse_tag_attr(attrs: &[Attribute]) -> Result<Option<i32>> {
    for attr in attrs {
        if attr.path().is_ident("packet") {
            let mut res = 0;

            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("tag") {
                    res = meta.value()?.parse::<LitInt>()?.base10_parse::<i32>()?;
                    Ok(())
                } else {
                    Err(meta.error("unrecognized argument"))
                }
            })?;

            return Ok(Some(res));
        }
    }

    Ok(None)
}

pub(crate) fn add_trait_bounds(generics: &mut Generics, data: &Data, trait_: TokenStream) {
    if generics.type_params().next().is_none() {
        return;
    }
    let fields: Vec<&Fields> = match data {
        Data::Struct(s) => vec![&s.fields],
        Data::Enum(e) => e.variants.iter().map(|v| &v.fields).collect(),
        Data::Union(_) => return,
    };
    let mut seen = std::collections::HashSet::new();
    let where_clause = generics.make_where_clause();
    for field in fields.into_iter().flatten() {
        let ty = &field.ty;
        if seen.insert(ty.to_token_stream().to_string()) {
            where_clause.predicates.push(parse_quote!(#ty: #trait_));
        }
    }
}
