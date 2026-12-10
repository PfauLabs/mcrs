#[doc(hidden)]
#[macro_export]
macro_rules! for_each_builtin {
    ($callback:ident) => {
        $callback! {
            RepairCost => "repair_cost",
        }
    };
}
