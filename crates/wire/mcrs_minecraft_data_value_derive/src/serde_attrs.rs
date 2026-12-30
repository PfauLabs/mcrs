use syn::punctuated::Punctuated;
use syn::{Attribute, Error, Expr, ExprLit, Lit, LitStr, Meta, Result, Token, parse_quote};

pub(crate) type Metas = Punctuated<Meta, Token![,]>;

pub(crate) fn metas(attrs: &[Attribute]) -> Result<Metas> {
    let mut all = Metas::new();
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("serde")) {
        all.extend(attr.parse_args_with(Metas::parse_terminated)?);
    }
    Ok(all)
}

pub(crate) fn has(metas: &Metas, name: &str) -> bool {
    metas.iter().any(|meta| meta.path().is_ident(name))
}

pub(crate) fn text(metas: &Metas, name: &str) -> Result<Option<LitStr>> {
    metas
        .iter()
        .find(|meta| meta.path().is_ident(name))
        .map(|meta| match &meta.require_name_value()?.value {
            Expr::Lit(ExprLit {
                lit: Lit::Str(text),
                ..
            }) => Ok(text.clone()),
            other => Err(Error::new_spanned(other, "expected a string")),
        })
        .transpose()
}

pub(crate) fn tag_of(key: &LitStr) -> LitStr {
    LitStr::new(&format!("(tag) {}", key.value()), key.span())
}

pub(crate) fn nested(metas: &Metas, list: &str) -> Result<Metas> {
    match metas.iter().find(|meta| meta.path().is_ident(list)) {
        Some(Meta::List(list)) => list.parse_args_with(Metas::parse_terminated),
        _ => Ok(Metas::new()),
    }
}

pub(crate) fn replace(
    attrs: &mut Vec<Attribute>,
    dropped: &[&str],
    added: impl IntoIterator<Item = Meta>,
) -> Result<()> {
    let mut metas: Metas = metas(attrs)?
        .into_iter()
        .filter(|meta| !dropped.iter().any(|name| meta.path().is_ident(name)))
        .collect();
    metas.extend(added);
    attrs.retain(|attr| {
        ["cfg", "allow", "expect"]
            .iter()
            .any(|name| attr.path().is_ident(name))
    });
    if !metas.is_empty() {
        attrs.push(parse_quote!(#[serde(#metas)]));
    }
    Ok(())
}
