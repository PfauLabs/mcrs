# mcrs_molang

A compiler for Molang expressions that does not depend on a game host. A host
declares its queries, and the compiler produces a program for an evaluator such
as `mcrs_molang_vm`. The crate is `no_std` and needs `alloc`.

The crate is at version 0.x. The API has no stability promise and can change in any
release.

## Example

```rust
use mcrs_molang::{
    CompileOptions, Expression, QueryRegistry, UseContext, Value, VariableLayout, compile_text,
};

let mut layout = VariableLayout::new();
let mut queries = QueryRegistry::new(UseContext::Entity);
let compiled = compile_text(
    "1 + 2 * 3",
    &mut layout,
    &mut queries,
    &CompileOptions::default(),
)
.unwrap();

assert!(matches!(
    compiled.expression,
    Expression::Constant(Value::Number(value)) if value == 7.0
));
```

## License

Licensed under either of Apache License, Version 2.0 (`LICENSE-APACHE`) or the MIT
license (`LICENSE-MIT`) at your option.
