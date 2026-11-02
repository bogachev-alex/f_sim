// Сверка хэшей в WASM с нативными:
// node wasm-determinism.mjs <pkg-dir> <seed> <ticks> <sandbox-hash> <scenario> <scenario-hash>
//   <match-hash> <full1-hash> <full2-hash> <full3-hash>
import { createRequire } from "node:module";
import path from "node:path";

const [pkg, seed, ticks, sandbox, scenario, scenarioHash, matchHash, full1, full2, full3] =
  process.argv.slice(2);
const require = createRequire(import.meta.url);
const wasm = require(path.resolve(pkg, "fsim_wasm.js"));
const checks = [
  ["песочница", wasm.determinism_hash(BigInt(seed), Number(ticks)), sandbox],
  [`сценарий ${scenario}`, wasm.scenario_hash(BigInt(seed), Number(ticks), scenario), scenarioHash],
  ["матч", wasm.match_hash(BigInt(seed), Number(ticks), "positional", "gegenpress"), matchHash],
  ["полный матч 1", wasm.full_match_hash(1n, "positional", "gegenpress", -1, 0.0, false), full1],
  [
    "полный матч 2 (дом, дождь)",
    wasm.full_match_hash(7n, "positional", "gegenpress", 0, 0.6, false),
    full2,
  ],
  [
    "полный матч 3 (тренер, direct)",
    wasm.full_match_hash(3n, "direct_long_ball", "positional", 1, 0.2, true),
    full3,
  ],
];
let ok = true;
for (const [name, got, native] of checks) {
  console.log(`${name}: wasm ${got}, native ${native}`);
  if (got !== native) ok = false;
}
if (!ok) {
  console.error("НЕСОВПАДЕНИЕ натив и WASM");
  process.exit(1);
}
console.log("совпадает");
