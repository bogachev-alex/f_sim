---
name: golden-hashes
description: When and how the determinism golden hashes change. Use when a determinism/golden test fails.
---
- Golden constants live in `crates/fsim-core/tests/determinism.rs` (`GOLDEN`, `GOLDEN_SCENARIO`, `GOLDEN_MATCH`).
- A failure after a real behavior change is expected. Edit them only if the brief lists that file in `allow`, using the printed `hash =` value, then run `verify golden` (native must equal WASM).
- A failure with no behavior change is a determinism bug: look for `HashMap`, non-`libm` math, uninitialised state, or reordered RNG draws. Do not "fix" it by updating the constant.
