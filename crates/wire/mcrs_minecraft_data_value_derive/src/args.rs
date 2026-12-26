use proc_macro::TokenStream;
use proc_macro2::Span;
use syn::{Error, Ident, LitStr, Path, Result, Type};

pub(crate) struct RegistryArgs {
    pub(crate) registry: Path,
    pub(crate) key: LitStr,
    pub(crate) unsupported: Vec<Ident>,
    pub(crate) only: bool,
    pub(crate) open: Option<Ident>,
    pub(crate) key_last: bool,
    pub(crate) mode: Option<Type>,
}

pub(crate) enum Args {
    Serde { text: Option<Ident> },
    RefuseNull,
    Registry(Box<RegistryArgs>),
}

pub(crate) fn args(tokens: TokenStream) -> Result<Args> {
    let serde_only = tokens.is_empty();
    let mut registry = None;
    let mut key = None;
    let mut unsupported = Vec::new();
    let mut only = false;
    let mut open = None;
    let mut key_last = false;
    let mut mode = None;
    let mut text = None;
    let mut refuse_null = false;
    let mut count = 0_usize;
    let parser = syn::meta::parser(|meta| {
        count += 1;
        if meta.path.is_ident("registry") {
            registry = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("key") {
            key = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("unsupported") {
            meta.parse_nested_meta(|entry| {
                unsupported.push(entry.path.require_ident()?.clone());
                Ok(())
            })?;
        } else if meta.path.is_ident("only") {
            only = true;
        } else if meta.path.is_ident("open") {
            open = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("key_last") {
            key_last = true;
        } else if meta.path.is_ident("mode") {
            mode = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("refuse_null") {
            refuse_null = true;
        } else if meta.path.is_ident("text") {
            text = Some(meta.value()?.parse()?);
        } else {
            return Err(meta.error(
                "expected `registry`, `key`, `unsupported`, `only`, `open`, `key_last`, `mode`, `refuse_null` or `text`",
            ));
        }
        Ok(())
    });
    syn::parse::Parser::parse(parser, tokens)?;
    match (registry, text) {
        (None, None) if serde_only => Ok(Args::Serde { text: None }),
        (None, None) if refuse_null && count == 1 => Ok(Args::RefuseNull),
        (None, Some(text)) if count == 1 => Ok(Args::Serde { text: Some(text) }),
        (Some(registry), None) if !refuse_null => Ok(Args::Registry(Box::new(RegistryArgs {
            registry,
            key: key.unwrap_or_else(|| LitStr::new("type", Span::call_site())),
            unsupported,
            only,
            open,
            key_last,
            mode,
        }))),
        _ => Err(Error::new(
            Span::call_site(),
            "these arguments do not go together",
        )),
    }
}
