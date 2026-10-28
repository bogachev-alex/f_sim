---
name: add-config-param
description: Add a tunable coefficient the project way (JSON config + serde struct + range check). Use before adding any numeric parameter.
---
1. Add the key to the right `config/*.json` (pick the file by subsystem: decision, defense, positioning, physics).
2. Add the field to the matching struct in `crates/fsim-core/src/config/<file>.rs` (structs use `deny_unknown_fields`) and a `check_range`/`check_order` line in its `from_json`.
3. Read it from the config struct in code; never hard-code the number.
4. If the struct is exposed in `Config`, nothing else to wire. New *files* need an entry in `embedded.rs`.
5. `verify fast fsim-core`. Hashes change if behavior changes (see skill golden-hashes).
