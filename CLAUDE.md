# Noera

## Coding standards

Write out types: every `let` binding (a destructuring `let` types its pattern), every closure
parameter and every closure return type, in `src/`, `tests/` and `build.rs`. Do not write `_` as
or inside a type, and drop a turbofish that an annotation makes redundant.

Exceptions, where the type cannot be written: closure and `impl Trait` values, macro internals,
and `for`, `match` and `if let` patterns.

## Pull requests

Start every description with `## Goal`, `## Acceptance criteria` and `## Out of scope`, as in
`.github/pull_request_template.md`. An independent spec review checks the change against them.

- Write them from the original request, before implementing. Never adjust them to fit the result; if
  the request changed, say what changed.
- List only what this pull request delivers. Name the plan file if there is one.
- Anything else, such as reading order or checks, goes below.
