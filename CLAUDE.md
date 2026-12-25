# Noera

## Coding standards

Write out types: every `let` binding (a destructuring `let` types its pattern), every closure
parameter and every closure return type, in `src/`, `tests/` and `build.rs`. Do not write `_` as
or inside a type, and drop a turbofish that an annotation makes redundant.

Exceptions, where the type cannot be written: closure and `impl Trait` values, macro internals,
and `for`, `match` and `if let` patterns.
