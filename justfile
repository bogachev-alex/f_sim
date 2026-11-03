set shell := ["bash", "-euo", "pipefail", "-c"]

# Все проверки этапа.
check: fmt-check clippy test gen-types wasm-determinism wasm-budget budget viewer-check plugin-test reqs

fmt:
    cargo fmt --all

fmt-check:
    cargo fmt --all -- --check

clippy:
    cargo clippy --workspace --all-targets -- -D warnings

test:
    cargo test --workspace

# Сборка WASM-таргета.
wasm-check:
    cargo build -p fsim-wasm --target wasm32-unknown-unknown --release

# Тест детерминизма: хэши в WASM (node) равны нативным, для песочницы, сценария, матча и
# трёх полных матчей (контекст и тренер).
wasm-determinism seed="42" ticks="2000" scenario="possession_flips": wasm-check
    rm -rf target/wasm-pkg
    wasm-bindgen --target nodejs --out-dir target/wasm-pkg target/wasm32-unknown-unknown/release/fsim_wasm.wasm
    echo '{"type":"commonjs"}' > target/wasm-pkg/package.json
    node scripts/wasm-determinism.mjs target/wasm-pkg {{seed}} {{ticks}} "$(cargo run -q --release -p fsim-cli -- determinism --seed {{seed}} --ticks {{ticks}})" {{scenario}} "$(cargo run -q --release -p fsim-cli -- determinism --seed {{seed}} --ticks {{ticks}} --scenario {{scenario}})" "$(cargo run -q --release -p fsim-cli -- determinism --seed {{seed}} --ticks {{ticks}} --game)" "$(cargo run -q --release -p fsim-cli -- determinism --full --seed 1)" "$(cargo run -q --release -p fsim-cli -- determinism --full --seed 7 --home 0 --rain 0.6)" "$(cargo run -q --release -p fsim-cli -- determinism --full --seed 3 --home 1 --rain 0.2 --coach --style-a direct_long_ball --style-b positional)"

# Бюджет скорости WASM-движка: кадры при `browser_speedup`, p99 и среднее.
wasm-budget: wasm-check
    rm -rf target/wasm-pkg
    wasm-bindgen --target nodejs --out-dir target/wasm-pkg target/wasm32-unknown-unknown/release/fsim_wasm.wasm
    echo '{"type":"commonjs"}' > target/wasm-pkg/package.json
    node scripts/wasm-budget.mjs target/wasm-pkg config

# Бюджет времени полного матча: три прогона, берётся минимум, выход при превышении.
budget:
    cargo build -q --release -p fsim-cli
    target/release/fsim match --check-budget --seed 1
    target/release/fsim match --check-budget --seed 2 --coach --style-a direct_long_ball
    target/release/fsim match --check-budget --seed 3 --home A --rain 0.5 --pitch-quality 0.3
    target/release/fsim batch --check-budget
    target/release/fsim perf

bench:
    cargo bench -p fsim-core

# Типы TypeScript из Rust (ts-rs).
gen-types:
    TS_RS_EXPORT_DIR="$(pwd)/viewer/src/generated" cargo test -q -p fsim-wasm export_bindings

# Сборка WASM для визуализатора.
viewer-wasm:
    cargo build -p fsim-wasm --target wasm32-unknown-unknown --release
    wasm-bindgen --target web --out-dir viewer/src/wasm target/wasm32-unknown-unknown/release/fsim_wasm.wasm

# Установка зависимостей визуализатора.
viewer-install:
    cd viewer && npm ci

# Проверка визуализатора: типы, тесты, сборка.
viewer-check: viewer-wasm gen-types
    cd viewer && npm run check

viewer-dev: viewer-wasm gen-types
    cd viewer && npm run dev

# Quick loop: format, lint, tests of one crate (default fsim-core).
fast crate="fsim-core":
    cargo fmt --all -- --check
    cargo clippy -q -p {{crate}} --all-targets -- -D warnings
    cargo test -q -p {{crate}}

# Tests of the DeepSeek Harness plugin (guard, verify, handoff).
plugin-test:
    npm --prefix tools/dsh/plugin test --silent

# Requirement ids cited anywhere must exist in docs/requirements.md; prints evidence status.
reqs:
    node scripts/check-requirements.mjs

# One-time: install the DSH profile `fsim` (lean tools + fsim-dsh bundle).
dsh-setup:
    bash scripts/dsh_setup.sh

# Run a task for the DSH agent in an isolated clone: just dsh-run <id> [--effort high]
dsh-run id *args:
    bash scripts/dsh_run.sh {{id}} {{args}}
