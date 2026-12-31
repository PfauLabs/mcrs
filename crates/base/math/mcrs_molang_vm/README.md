# mcrs_molang_vm

A scalar evaluator of the programs that the `mcrs_molang` compiler makes. The
crate is `no_std` and needs `alloc`.

The crate is at version 0.x. The API has no stability promise and can change in any
release.

## Example

```rust
use mcrs_molang::{
    CompileOptions, QueryRegistry, UseContext, Value, VariableLayout, compile_text,
};
use mcrs_molang_vm::{QueryValues, ScalarVm, Subject, Variables};

let mut layout = VariableLayout::new();
let mut registry = QueryRegistry::new(UseContext::Entity);
let compiled = compile_text(
    "variable.speed = 4; return variable.speed * 2;",
    &mut layout,
    &mut registry,
    &CompileOptions::default(),
)
.unwrap();

let mut variables = Variables::new(&layout);
let queries = QueryValues::new(registry.slot_count());
let mut subject = Subject {
    variables: &mut variables,
    queries: &queries,
    this: 0.0,
    random: None,
};
let value = ScalarVm::new().evaluate(&compiled.expression, &mut subject);

assert!(matches!(value, Value::Number(number) if number == 8.0));
```

## License

Licensed under either of Apache License, Version 2.0 (`LICENSE-APACHE`) or the MIT
license (`LICENSE-MIT`) at your option.
