---
allow: crates/fsim-wasm/src/**, crates/fsim-core/src/live_match.rs, viewer/src/**.ts, viewer/src/style.css, viewer/index.html, crates/fsim-core/tests/new_*.rs
---
# m5-005: viewer layers (candidates, runs, intent)

Goal: the viewer shows three new debug layers fed from the engine: (1) the carrier's top-4
decision candidates as arrows with utility, the chosen one highlighted; (2) active off-ball
runs as arrows; (3) the current team intent as text at the pitch edge. Spec:
`docs/08-viewer.md` §5 (read only that section).

Requirements: REQ-M5-005

Read first (nothing else): `crates/fsim-wasm/src/info.rs` (`FrameLayout`), `sink.rs`
(`RecordingSink`), `lib.rs` (`Engine`, `run_to`, `Inner::Live`); `viewer/src/frames.ts`
(`FrameStore`, `Snapshot`, `sample`), `render.ts` (`draw`, `drawDuties` as the pattern),
`ui.ts` (`LAYERS`, `LayerKey`), `main.ts` (where `layers` reach `draw`);
`fsim-core`: `LiveMatch::{last_decision, intent, runs}` (pub), `decision::{Decision, Candidate, Kind}`,
`intent::{Attack, Defence}`, `runs::{Run, RunKind}`, and `positioning::team_to_world`.

Design (keep the frame flat `f32`, no JSON in frames):
1. `FrameLayout` gets `debug_offset` and `debug_fields` (ts-rs regenerates the TS type via
   `just gen-types`; do not hand edit `viewer/src/generated`). Debug block per frame:
   - per team (2): `attack_intent`, `defence_intent` as enum indices (document the order in
     a Rust doc comment AND a TS const array of names in viewer);
   - decision: `dec_tick` (tick of the decision, -1 if none), `dec_team`, `dec_chosen`
     (index into candidates or -1), then 4 candidates x `[kind, to_slot_global_or_255,
     x_world, y_world, u, p]`; pad missing with kind = -1;
   - runs: per team up to `MAX_RUNS` x `[slot_global, kind, tx_world, ty_world]`, pad with
     slot = -1.
   All points converted to world coordinates (`team_to_world`).
2. `RecordingSink` gets a `set_debug(&[f32])`-style field filled by the `Engine` from the
   live match before each step (one tick of lag is fine); for sandbox/scenario modes the
   debug block is all pads (`dec_tick = -1`, kinds -1, slots -1, intents -1).
   Zero changes to fsim-core hot loop; if you need accessors on `LiveMatch`, add small
   `pub fn`s in `live_match.rs`.
3. Viewer: extend `Snapshot` with `debug` (decision, runs, intents; use the same
   interpolation-free "latest frame b" rule as `duty`); keep `emptySnapshot` in sync.
   New layers in `ui.ts`/`render.ts`: `candidates` ("Кандидаты"), `runs` ("Рывки"),
   `intent` ("Намерение"), all default off.
   - candidates: arrow from the carrier to each candidate point, width/alpha by rank,
     label with utility (3 decimals) next to the arrowhead, chosen one in a highlight
     colour; show only if the decision is younger than `DEBUG_DECISION_FADE_S` (name it, 1.0 s)
     in match time, fading with age.
   - runs: dashed arrow from the runner to the run target, colour by kind (Behind / Overlap /
     Check) with a small legend text.
   - intent: text for each team at its own side edge of the pitch, e.g.
     `A: атака — прогрессия слева / оборона — прессинг` (Russian names for all enum values).
4. Tests: `viewer/src/frames.test.ts` is existing (read-only): add `viewer/src/debug.test.ts`
   that builds a synthetic frame with a known debug block and checks the parsing into the
   snapshot (candidates, runs, intents, pads). Add a Rust test `tests/new_debug_layout.rs` in
   `crates/fsim-wasm/tests/` (or fsim-core if wasm tests are impractical): layout offsets are
   consistent (`stride == debug_offset + debug_fields`) and a live match yields at least one
   frame with `dec_tick >= 0`.
5. Native vs WASM determinism hash must stay the same: the debug block is output only.

Acceptance:
- `verify fast` for the crates you touched, then `verify full` passes (includes `just gen-types`
  freshness, tsc, vitest, vite build)
- Golden hashes unchanged (do NOT edit `determinism.rs`)
- Handoff `notes`: new `stride`, list of enum name orders used.

Out of scope: tuning intent flapping, per-layer debug mask API, panels, inspector, compare mode
(M11), any engine behavior change. I (Claude) will do the visual check in the browser.
